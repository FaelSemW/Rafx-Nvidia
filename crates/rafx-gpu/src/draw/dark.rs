// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from sanzaru-js/Bedrock (`crates/larp-gpu/src/draw/dark.rs`, GPL-3.0-or-later).

//! Pre-warms changed buffer views during dark/loading screens (`RAFX_VIEWS_DARK`)
//! before the first gameplay frame arrives.
//!
//! While no world is rendered (black transition or load screen), no draw list
//! runs `State::heap_buffers`, so descriptor writes, slot frees, and shadow
//! copy updates accumulate until the first world frame hits a 80-431 ms stall
//! processing 32k-92k changed slots at once. After two whole frames without a
//! heap pass, the frame pacer spends spare flip-wait time before `deadline`
//! resolving named slots incrementally under `HEAP_PICKS`, yielding immediately
//! with a 2 ms margin or when a real heap pass begins.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use super::{HEAP_PASS, HEAP_PICKS, Picked, Picks, joined, longpass};
use crate::descriptor::Heap;
use crate::descriptor::host::{HostHeap, device_removed};

/// Whole frames without a pass before pre-warming starts.
const AFTER: u64 = 2;
/// Time left before flip deadline.
const MARGIN: Duration = Duration::from_millis(2);
/// Views pulled per batch from the heap's changed set.
const BATCH: usize = 64;

fn enabled() -> bool {
    crate::enabled_by_default("RAFX_VIEWS_DARK")
}

/// Uses spare time before `deadline` while black/loading screens run without a
/// heap pass. Returns time spent pre-warming.
#[inline]
pub(crate) fn until(deadline: Instant) -> Duration {
    if without_pass(crate::frame::current(), HEAP_PASS.completed.load(Relaxed)) && enabled() {
        spend(deadline)
    } else {
        Duration::ZERO
    }
}

fn without_pass(frame: u64, completed: u64) -> bool {
    frame.saturating_sub(completed) >= AFTER
}

#[cold]
#[inline(never)]
fn spend(deadline: Instant) -> Duration {
    let started = Instant::now();
    let Some(stop) = deadline.checked_sub(MARGIN).filter(|&stop| stop > started) else {
        return Duration::ZERO;
    };
    let looked = look_ahead(|| HEAP_PASS.in_flight.load(Relaxed) != 0 || Instant::now() >= stop);
    let took = started.elapsed();
    if let Some(looked) = looked {
        lock().add(&looked, took, Instant::now());
        SPENT.store(true, Relaxed);
    }
    took
}

#[derive(Default)]
struct Looked {
    views: u64,
    made: u64,
    left: u64,
}

fn look_ahead(over: impl Fn() -> bool) -> Option<Looked> {
    let mut guard = match HEAP_PICKS.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(e)) => e.into_inner(),
        Err(TryLockError::WouldBlock) => return None,
    };
    let heaps = crate::descriptor::made_view_heaps();
    if heaps.is_empty() || device_removed().is_some() {
        return None;
    }
    let kept = guard.get_or_insert_with(Default::default);
    let mut looked: Option<Looked> = None;
    for &at in &heaps {
        // SAFETY: registered heaps stay live while `HEAP_PICKS` is locked
        // (`descriptor::made_view_heaps`).
        let heap = crate::descriptor::heap(at as crate::object::This);
        let Some(host) = heap.host().filter(|host| host.strides_gpu().is_some()) else {
            continue;
        };
        let key = std::ptr::from_ref(host) as usize;
        if heaps.len() > 1 && !kept.contains_key(&key) {
            continue;
        }
        let of_heap = look_at_named(kept.entry(key).or_default(), heap, host, &over);
        let all = looked.get_or_insert_default();
        all.views += of_heap.views;
        all.made += of_heap.made;
        all.left += of_heap.left;
    }
    looked
}

fn look_at_named(
    picks: &mut Picks,
    heap: &Heap,
    host: &HostHeap,
    over: &impl Fn() -> bool,
) -> Looked {
    name(picks, host);
    let mut made = 0u64;
    let gone = std::cell::Cell::new(false);
    let views = look_until(
        |from, out| host.buffer_changes_from(from, BATCH, out),
        |slot| {
            if look(picks, heap, host, slot) {
                made += 1;
                if made.is_multiple_of(64)
                    && let Some(why) = device_removed()
                {
                    gone.set(true);
                    let view = heap.handle(slot).and_then(crate::descriptor::view);
                    tracing::error!(
                        why,
                        slot,
                        ?view,
                        "host device: removed while buffer views were made ahead of a pass; one of the last 64 made, up to this one"
                    );
                    crate::host::log_removal_context();
                }
            }
        },
        |rest| host.name_again(rest.iter().copied()),
        || gone.get() || over(),
    );
    Looked {
        views,
        made,
        left: host.buffer_changes_waiting(),
    }
}

fn name(picks: &mut Picks, host: &HostHeap) {
    let seq = crate::descriptor::stage::seq();
    let ended = crate::descriptor::ended_count();
    let changes = crate::descriptor::stage::changes_in(picks.seq, seq);
    let entries = crate::descriptor::ended_in(picks.ended, ended);
    match named(picks, changes, entries) {
        Some(slots) => host.name_again(slots),
        None => {
            host.name_again(host.buffer_slots());
            host.name_again(picks.slots.keys().copied());
        }
    }
    (picks.seq, picks.ended) = (seq, ended);
    picks.passes = picks.passes.max(1);
}

fn named<T>(
    picks: &Picks<T>,
    changes: Option<Vec<(u64, u64)>>,
    entries: Option<Vec<u32>>,
) -> Option<Vec<u32>> {
    let (changes, entries) = (changes?, entries?);
    if picks.passes == 0 {
        return None;
    }
    let mut slots = Vec::new();
    for entry in entries {
        slots.extend(
            picks
                .by_entry
                .range((entry, 0)..=(entry, u32::MAX))
                .map(|&(_, slot)| slot),
        );
    }
    if !changes.is_empty() {
        // Need mutable scratch on `Picks` only if using `slots_meeting`; walk
        // buckets directly here or fall back to meeting helper cleanly.
        let changes = joined(changes);
        for &watch in &picks.large_watches {
            if super::meets(&changes, watch) {
                slots.extend(picks.by_watch[&watch].iter().copied());
            }
        }
        let mut seen = Vec::new();
        for &(start, end) in &changes {
            if end <= start {
                continue;
            }
            let first = start >> super::WATCH_BUCKET_SHIFT;
            let last = (end - 1) >> super::WATCH_BUCKET_SHIFT;
            for (_, watches) in picks.by_bucket.range(first..=last) {
                for &watch in watches {
                    if watch.0 < end && watch.1 > start && !seen.contains(&watch) {
                        seen.push(watch);
                        slots.extend(picks.by_watch[&watch].iter().copied());
                    }
                }
            }
        }
    }
    Some(slots)
}

fn look_until(
    mut take: impl FnMut(u32, &mut Vec<u32>),
    mut look: impl FnMut(u32),
    back: impl FnOnce(&[u32]),
    over: impl Fn() -> bool,
) -> u64 {
    let mut batch = Vec::with_capacity(2 * BATCH);
    let (mut from, mut looked) = (0, 0);
    loop {
        batch.clear();
        take(from, &mut batch);
        let Some(&last) = batch.last() else {
            return looked;
        };
        from = (last | 63).saturating_add(1);
        for (n, &slot) in batch.iter().enumerate() {
            if over() {
                back(&batch[n..]);
                return looked;
            }
            look(slot);
            looked += 1;
        }
    }
}

fn look(picks: &mut Picks, heap: &Heap, host: &HostHeap, slot: u32) -> bool {
    let handle = heap.handle(slot);
    let (view, made) = handle.map_or((None, false), |handle| host.mirror_and_noted(slot, handle));
    let now = match (&view, handle) {
        (Some(view), Some(handle)) => {
            crate::descriptor::host::buffer_copy_watched(view).map(|(found, watch)| {
                let copy = found.map(|((shadow, address, len), _)| {
                    (shadow.shared(), address, address + len)
                });
                Picked {
                    copy,
                    watch,
                    entry: crate::descriptor::entry_at(handle),
                }
            })
        }
        _ => None,
    };
    picks.update(slot, now);
    made
}

struct Dark {
    frames: u64,
    views: u64,
    made: u64,
    left: u64,
    us: u64,
    longest_us: u64,
    last: Option<Instant>,
}

const NOTHING: Dark = Dark {
    frames: 0,
    views: 0,
    made: 0,
    left: 0,
    us: 0,
    longest_us: 0,
    last: None,
};

static DARK: Mutex<Dark> = Mutex::new(NOTHING);
static SPENT: AtomicBool = AtomicBool::new(false);
static SAID: AtomicU64 = AtomicU64::new(0);

fn lock() -> std::sync::MutexGuard<'static, Dark> {
    DARK.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Dark {
    fn add(&mut self, looked: &Looked, took: Duration, now: Instant) {
        let us = took.as_micros() as u64;
        self.frames += 1;
        self.views += looked.views;
        self.made += looked.made;
        self.left = looked.left;
        self.us += us;
        self.longest_us = self.longest_us.max(us);
        self.last = Some(now);
    }
}

#[inline]
pub(super) fn presented() {
    if SPENT.load(Relaxed)
        && !without_pass(crate::frame::current(), HEAP_PASS.completed.load(Relaxed))
    {
        say();
    }
}

#[cold]
#[inline(never)]
fn say() {
    SPENT.store(false, Relaxed);
    let dark = std::mem::replace(&mut *lock(), NOTHING);
    let Some(last) = dark.last.filter(|_| dark.views != 0) else {
        return;
    };
    let pass = longpass::since(last);
    if SAID.fetch_add(1, Relaxed) == 0 {
        tracing::info!(
            "views on a black screen (RAFX_VIEWS_DARK): pre-warmed buffer views while no world pass ran"
        );
    }
    tracing::info!(
        frames = dark.frames,
        views = dark.views,
        made = dark.made,
        ms = dark.us as f64 / 1e3,
        longest_ms = dark.longest_us as f64 / 1e3,
        left = dark.left,
        next_pass_ms = pass.ms,
        next_pass_views = pass.slots,
        next_pass_why = pass.why,
        "views on a black screen: over"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    #[test]
    fn the_work_begins_after_two_whole_frames_without_a_pass() {
        assert_eq!(
            [7, 8, 9, 10, 300].map(|frame| without_pass(frame, 8)),
            [false, false, false, true, true]
        );
        assert_eq!([1, 2].map(|frame| without_pass(frame, 0)), [false, true]);
    }

    fn take(named: &RefCell<BTreeSet<u32>>, from: u32, out: &mut Vec<u32>) {
        let mut named = named.borrow_mut();
        while out.len() < BATCH {
            let Some(&first) = named.range(from..).next() else {
                return;
            };
            let group: Vec<u32> = named.range(first..=(first | 63)).copied().collect();
            for slot in group {
                named.remove(&slot);
                out.push(slot);
            }
        }
    }

    #[test]
    fn what_is_not_looked_at_in_time_stays_named() {
        let named = RefCell::new((0..200).collect::<BTreeSet<u32>>());
        let (mut seen, asked) = (Vec::new(), Cell::new(0));
        let looked = look_until(
            |from, out| take(&named, from, out),
            |slot| seen.push(slot),
            |rest| named.borrow_mut().extend(rest),
            || {
                asked.set(asked.get() + 1);
                asked.get() > 80
            },
        );
        assert_eq!(looked, 80);
        assert_eq!(seen, (0..80).collect::<Vec<u32>>());
        assert_eq!(*named.borrow(), (80..200).collect::<BTreeSet<u32>>());
    }

    #[test]
    fn a_view_named_again_meanwhile_waits_for_the_next_frame() {
        let named = RefCell::new(BTreeSet::from([3, 70]));
        let mut seen = Vec::new();
        for _ in 0..2 {
            let looked = look_until(
                |from, out| take(&named, from, out),
                |slot| {
                    assert!(seen.len() < 4, "asked for over and over");
                    seen.push(slot);
                    named.borrow_mut().insert(slot);
                },
                |_| panic!("never over"),
                || false,
            );
            assert_eq!(looked, 2);
        }
        assert_eq!(seen, [3, 70, 3, 70]);
        assert_eq!(*named.borrow(), BTreeSet::from([3, 70]));
    }

    #[test]
    fn releases_and_changed_copies_name_the_views_that_read_them() {
        fn none<T>() -> Option<Vec<T>> {
            Some(Vec::new())
        }
        let mut picks = Picks::<u32>::default();
        let copy = Arc::new(0);
        for (slot, at, entry) in [(1, 0x1000, Some(7)), (2, 0x1100, Some(7)), (3, 0x1200, None)] {
            let copy = Some((copy.clone(), at, at + 0x100));
            picks.update(
                slot,
                Some(Picked {
                    copy,
                    watch: (at, at + 0x100),
                    entry,
                }),
            );
        }
        assert_eq!(named(&picks, none(), none()), None);
        picks.passes = 1;
        assert_eq!(named(&picks, none(), none()), none());
        assert_eq!(named(&picks, none(), Some(vec![7, 9])), Some(vec![1, 2]));
        assert_eq!(
            named(&picks, Some(vec![(0x1280, 0x1281)]), none()),
            Some(vec![3])
        );
        assert_eq!(named(&picks, None, none()), None);
        assert_eq!(named(&picks, none(), None), None);
    }

    const SLOTS: u32 = 300;
    const ENTRIES: u32 = 40;
    const PAGES: u32 = 9;

    struct World {
        records: Vec<Option<(u32, u32)>>,
        generations: Vec<u32>,
        copies: Vec<Arc<u32>>,
        named: RefCell<BTreeSet<u32>>,
        ended: Vec<u32>,
        told: Vec<(u64, u64)>,
    }

    impl World {
        fn new() -> Self {
            World {
                records: vec![None; SLOTS as usize],
                generations: vec![1; ENTRIES as usize],
                copies: (0..PAGES).map(Arc::new).collect(),
                named: RefCell::default(),
                ended: Vec::new(),
                told: Vec::new(),
            }
        }

        fn range(page: u32) -> (u64, u64) {
            (u64::from(page) << 12, u64::from(page + 1) << 12)
        }

        fn event(&mut self, random: u32) {
            let what = random / 8;
            let (slot, entry, page) = (what % SLOTS, what / SLOTS % ENTRIES, what % PAGES);
            match random % 8 {
                0..=3 => {
                    self.records[slot as usize] = Some((entry, self.generations[entry as usize]));
                    self.named.borrow_mut().insert(slot);
                }
                4 => {
                    self.records[slot as usize] = None;
                    self.named.borrow_mut().insert(slot);
                }
                5 | 6 => {
                    self.generations[entry as usize] += 1;
                    self.ended.push(entry);
                }
                _ => {
                    self.copies[page as usize] = Arc::new(what);
                    self.told.push(Self::range(page));
                }
            }
        }

        fn look(&self, slot: u32) -> Option<Picked<u32>> {
            let (entry, generation) = self.records[slot as usize]?;
            if self.generations[entry as usize] != generation {
                return None;
            }
            let page = entry % PAGES;
            let watch = Self::range(page);
            let copy = Some((self.copies[page as usize].clone(), watch.0, watch.1));
            Some(Picked {
                copy,
                watch,
                entry: Some(entry),
            })
        }

        fn round(&self, picks: &mut Picks<u32>, most: u64) {
            let changes = self.told[picks.seq as usize..].to_vec();
            let entries = self.ended[picks.ended as usize..].to_vec();
            match named(picks, Some(changes), Some(entries)) {
                Some(slots) => self.named.borrow_mut().extend(slots),
                None => self.named.borrow_mut().extend(0..SLOTS),
            }
            (picks.seq, picks.ended) = (self.told.len() as u64, self.ended.len() as u64);
            picks.passes = picks.passes.max(1);
            let looked = Cell::new(0);
            look_until(
                |from, out| take(&self.named, from, out),
                |slot| {
                    looked.set(looked.get() + 1);
                    picks.update(slot, self.look(slot));
                },
                |rest| self.named.borrow_mut().extend(rest),
                || looked.get() >= most,
            );
        }
    }

    #[test]
    fn a_pass_after_dark_frames_finds_every_view_as_it_is() {
        for seed in 1..=40u32 {
            let mut state = seed;
            let mut random = || {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state
            };
            let (mut world, mut picks) = (World::new(), Picks::default());
            for _ in 0..30 {
                for _ in 0..random() % 60 {
                    world.event(random());
                }
                world.round(&mut picks, u64::from(random() % 120));
            }
            for _ in 0..20 {
                world.event(random());
            }
            world.round(&mut picks, u64::MAX);
            assert!(world.named.borrow().is_empty());
            for slot in 0..SLOTS {
                let as_it_is = match (picks.slots.get(&slot), world.look(slot)) {
                    (None, None) => true,
                    (Some(kept), Some(now)) => kept.same(&now),
                    _ => false,
                };
                assert!(as_it_is, "seed {seed}, slot {slot}");
            }
        }
    }
}
