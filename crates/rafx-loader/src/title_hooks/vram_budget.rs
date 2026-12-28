//! Dynamic streaming VRAM pool backoff (`RAFX_HOOK_VRAM_BUDGET`, on by default):
//! leaves the title's streamed texture pool untouched while card VRAM fits, and
//! only throttles streamed budget when WDDM spill exceeds 384 MiB for 10 seconds.
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-loader/src/title_hooks/vram_budget.rs`,
//! GPL-3.0-or-later).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};

use super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "vram-budget",
    switch: "RAFX_HOOK_VRAM_BUDGET",
    class: Class::Tier,
    what: "streamed textures: the title keeps fewer while card VRAM spills",
    plan,
    live: Some(&LIVE),
    report: Some(report),
};

static LIVE: AtomicBool = AtomicBool::new(true);

const SIZE_FN: (usize, [u8; 8]) = (0x67_E510, [0x48, 0x8B, 0x05, 0x49, 0xFB, 0x5B, 0x09, 0xC3]);
const USED_FN: (usize, [u8; 8]) = (0x67_E520, [0x48, 0x8B, 0x05, 0xB1, 0x41, 0x25, 0x09, 0xC3]);
const SIZE: usize = 0x9C3_E060;
const USED: usize = 0x98D_26D8;

const EVICTS: (usize, [u8; 5]) = (0x3E4_48A8, [0xE8, 0x73, 0x9C, 0x83, 0xFC]);
const LOADS: (usize, [u8; 5]) = (0x1B_2BFC, [0xE8, 0x1F, 0xB9, 0x4C, 0x00]);
const LEFT: (usize, [u8; 5]) = (0x67_E4CE, [0xE8, 0x4D, 0x00, 0x00, 0x00]);

const TRAP: usize = 0x227_9DAA;
const AFTER_TRAP: [u8; 2] = [0xEB, 0x94];
const LOADING: [usize; 2] = [0xAB7_31E0, 0x744_6278];

const MB: u64 = 1 << 20;
const HEADROOM: u64 = 192 * MB;
const PLENTY: u64 = 768 * MB;
const SPILLED: u64 = 384 * MB;
const SPILLED_FOR: u32 = 40;
const FREE_FOR: u32 = 20;
const FITS_FOR: u32 = 60 * 4;
const PATIENCE: u32 = 5 * 60 * 4;
const EARLY_MAX: u32 = 2;
const SETTLE_MS: u64 = 35_000;
const KEPT: u64 = 3;
const POOL_KEPT: u64 = 3;
const DEEP_MS: u64 = 5 * 60 * 1000;
const RISE: u64 = 32 * MB;
const CUT_MIN: u64 = 64 * MB;
const SLACK: u64 = 256 * MB;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub demoted: u64,
    pub room: u64,
    pub capacity: u64,
}

impl Reading {
    fn short(&self) -> u64 {
        self.demoted.saturating_sub(self.room)
    }

    fn spare(&self) -> u64 {
        self.room.saturating_sub(self.demoted)
    }
}

fn least(size: u64, in_use: u64) -> u64 {
    (in_use / 4 * KEPT).max(size / 8 * POOL_KEPT)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Did {
    Nothing,
    Cut(u64),
    Raised,
    Ended,
}

#[derive(Debug, Default)]
struct Budget {
    cap: Option<u64>,
    spilled: u32,
    free: u32,
    fits: u32,
    calm: u32,
    cut: Option<Cut>,
    early: u32,
    by_time: bool,
}

#[derive(Clone, Copy, Debug)]
struct Cut {
    at: u64,
    since: u64,
    coming: u64,
    all: u64,
    least: u64,
    capacity: u64,
}

impl Budget {
    fn step(&mut self, now: u64, size: u64, used: u64, r: Option<Reading>) -> Did {
        let r = r.unwrap_or(Reading { demoted: 0, room: u64::MAX / 2, capacity: 0 });
        let count = |n: u32, more: bool| if more { n.saturating_add(1) } else { 0 };
        let back = self.cut.is_some_and(|c| r.capacity >= c.capacity + c.all + HEADROOM);
        let spilled = r.short() >= SPILLED && r.room < PLENTY;
        self.spilled = count(self.spilled, spilled);
        self.free = count(self.free, back || r.spare() >= HEADROOM);
        self.fits = count(self.fits, r.short() == 0);
        self.calm = count(self.calm, !spilled);

        if let Some(c) = &mut self.cut
            && now.saturating_sub(c.since) >= DEEP_MS
        {
            c.least = c.least.max(size / 2);
        }

        if self.spilled >= SPILLED_FOR
            && let Some(by) = self.missing(now, used, r)
        {
            let in_use = used.min(size);
            let least = self.cut.map_or(least(size, in_use), |c| c.least);
            let from = self.cap.map_or(in_use, |c| c.min(in_use));
            let to = from.saturating_sub(by).max(least);
            if to < self.cap.unwrap_or(size) {
                let by = from.saturating_sub(to);
                self.early += u32::from(std::mem::take(&mut self.by_time));
                self.cut = Some(Cut {
                    at: now,
                    since: self.cut.map_or(now, |c| c.since),
                    coming: self.coming(now) + by,
                    all: self.cut.map_or(0, |c| c.all) + by,
                    least,
                    capacity: r.capacity,
                });
                self.cap = Some(to);
                return Did::Cut(by);
            }
        }
        let Some(cap) = self.cap else {
            return Did::Nothing;
        };
        let deep = self.cut.map(|c| c.least).filter(|l| cap < *l);
        let free = self.free >= FREE_FOR;
        let fits = self.fits >= FITS_FOR && used + SLACK >= cap;
        let calm = self.calm >= PATIENCE << self.early.min(EARLY_MAX);
        let to = match deep {
            _ if free || fits || calm => cap + RISE,
            Some(least) => least.min(cap + RISE),
            None => return Did::Nothing,
        };
        self.by_time = calm && !free;
        self.cap = Some(to).filter(|c| *c < size);
        if self.cap.is_none() {
            self.cut = None;
            return Did::Ended;
        }
        Did::Raised
    }

    fn coming(&self, now: u64) -> u64 {
        self.cut.filter(|c| now.saturating_sub(c.at) < SETTLE_MS).map_or(0, |c| c.coming)
    }

    fn missing(&self, now: u64, used: u64, r: Reading) -> Option<u64> {
        let coming = self.coming(now);
        if coming == 0 && self.cap.is_some_and(|c| used > c + SLACK) {
            return None;
        }
        (r.demoted + HEADROOM)
            .checked_sub(r.room)?
            .checked_sub(coming)
            .filter(|b| *b >= CUT_MIN)
    }

    fn withheld(&self, size: u64) -> u64 {
        self.cap.map_or(0, |c| size.saturating_sub(c))
    }
}

fn raised(used: u64, withheld: u64) -> u64 {
    used.saturating_add(withheld)
}

fn raised_within(size: u64, used: u64, withheld: u64) -> u64 {
    raised(used, withheld).min(size)
}

static BUDGET: Mutex<Budget> = Mutex::new(Budget {
    cap: None,
    spilled: 0,
    free: 0,
    fits: 0,
    calm: 0,
    cut: None,
    early: 0,
    by_time: false,
});
static WITHHELD: AtomicU64 = AtomicU64::new(0);
static SEEN: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static ROSE: AtomicBool = AtomicBool::new(false);

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("streaming pool size", SIZE_FN.0, &SIZE_FN.1)?;
    d.relies_on("streaming pool use", USED_FN.0, &USED_FN.1)?;
    d.relies_on("after the streaming trap", TRAP + 1, &AFTER_TRAP)?;
    let (told, within) = (used_raised as *const () as usize, used_within_size as *const () as usize);
    d.retarget("streaming: what to give back", EVICTS.0, EVICTS.1, told)?;
    d.retarget("streaming: what may load", LOADS.0, LOADS.1, within)?;
    d.retarget("streaming: what is left", LEFT.0, LEFT.1, within)?;
    d.code("streaming: over budget in a load", TRAP, &[0xCC], &[0x90])?;
    Ok("follows the card's memory".into())
}

fn title_u64(at: usize) -> u64 {
    unsafe { (*(title(at) as *const AtomicU64)).load(Relaxed) }
}

fn loading() -> bool {
    let byte = |at| unsafe { (*(title(at) as *const AtomicU8)).load(Relaxed) };
    waits(byte(LOADING[0]), byte(LOADING[1]))
}

fn waits(blocking: u8, screens: u8) -> bool {
    blocking & 1 != 0 || screens > 1
}

fn withheld_now() -> u64 {
    let w = WITHHELD.load(Relaxed);
    if w == 0 || !LIVE.load(Relaxed) || loading() { 0 } else { w }
}

extern "win64" fn used_raised() -> u64 {
    raised(title_u64(USED), withheld_now())
}

extern "win64" fn used_within_size() -> u64 {
    raised_within(title_u64(SIZE), title_u64(USED), withheld_now())
}

pub fn wanted() -> bool {
    super::installed().contains(&HOOK.name)
}

pub fn reading(r: Option<Reading>) {
    if !wanted() {
        return;
    }
    static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let now = BEGAN.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64;
    let (size, used) = (title_u64(SIZE), title_u64(USED));
    if size == 0 {
        return;
    }
    let mut b = BUDGET.lock().unwrap_or_else(|e| e.into_inner());
    let did = b.step(now, size, used, r);
    let withheld = b.withheld(size);
    drop(b);
    WITHHELD.store(withheld, Relaxed);
    SEEN[0].fetch_add(1, Relaxed);
    SEEN[4].fetch_max(withheld, Relaxed);
    let rose = matches!(did, Did::Raised | Did::Ended);
    if did == Did::Nothing {
        return;
    }
    let turned = ROSE.swap(rose, Relaxed) != rose;
    if !rose {
        SEEN[1].fetch_add(1, Relaxed);
    }
    if turned {
        SEEN[if rose { 2 } else { 3 }].fetch_add(1, Relaxed);
    }
    if turned || !rose || did == Did::Ended {
        let r = r.unwrap_or_default();
        tracing::info!(
            ?did,
            withheld_mb = withheld / MB,
            used_mb = used / MB,
            size_mb = size / MB,
            demoted_mb = r.demoted / MB,
            room_mb = r.room / MB,
            short_mb = r.short() / MB,
            capacity_mb = r.capacity / MB,
            "vram budget: cap on title streamed textures updated"
        );
    }
}

fn report() -> String {
    let n = |i: usize| SEEN[i].load(Relaxed);
    if n(0) == 0 {
        return "no card-memory readings yet".into();
    }
    format!(
        "withheld_mb={} of size_mb={} used_mb={} most_mb={} cuts={} rises={} turned_back={} loading={}",
        WITHHELD.load(Relaxed) / MB,
        title_u64(SIZE) / MB,
        title_u64(USED) / MB,
        n(4) / MB,
        n(1),
        n(2),
        n(3),
        u8::from(loading()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u64 = 6_236 * MB;
    const LEAST: u64 = SIZE / 8 * 3;

    fn r(demoted: u64, room: u64) -> Option<Reading> {
        Some(Reading { demoted: demoted * MB, room: room * MB, capacity: 15_000 * MB })
    }

    fn steps(b: &mut Budget, from: u64, n: u64, used: u64, r: Option<Reading>) -> Vec<Did> {
        (0..n).map(|i| b.step(from + i * 250, SIZE, used * MB, r)).filter(|d| *d != Did::Nothing).collect()
    }

    #[test]
    fn unsigned_and_loading_checks() {
        assert_eq!(raised_within(100, 40, 70), 100);
        assert_eq!(100i64 - raised(40, 70) as i64, -10);
        assert!(!waits(0, 0) && !waits(0, 1) && waits(1, 0) && waits(0, 2));
    }

    #[test]
    fn small_spills_leave_cap_untouched_and_big_spills_wait_ten_seconds() {
        let mut b = Budget::default();
        assert_eq!(steps(&mut b, 0, 400, 3_100, r(300, 0)), []);
        assert_eq!(b.withheld(SIZE), 0);
        assert_eq!(steps(&mut b, 100_000, 39, 5_000, r(500, 0)), []);
        let did = steps(&mut b, 109_750, 1, 5_000, r(500, 0));
        assert_eq!(did, [Did::Cut(692 * MB)]);
        assert_eq!(b.cap, Some((5_000 - 692) * MB));
        // Even large cuts respect LEAST.
        let mut b2 = Budget::default();
        let did = steps(&mut b2, 0, 1_000, 1_000, r(2_000, 0));
        assert_eq!(did, [Did::Cut(0)]);
        assert_eq!(b2.cap, Some(LEAST));
    }
}
