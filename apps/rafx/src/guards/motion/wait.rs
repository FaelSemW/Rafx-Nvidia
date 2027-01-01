//! The threads that sleep on the lock of a motion task's node, looked after (`node_wait.rs` of Tequila via Bedrock).

use std::ffi::c_void;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use super::{LOCK, Motion, WAKE, count};

pub(super) const SLEEP: usize = 0x6180;

pub(super) const CALLS: [usize; 7] = [
    0x21_7F59, 0x495_35FC, 0x4F6_5C3C, 0x50E_4C16, 0x527_3040, 0x53E_5C3B, 0x542_26BF,
];

pub(super) const RELIES_ON: [(usize, &[u8]); 8] = [
    (0x21_7E55, &[0x48, 0x8D, 0x5F, 0x08]),
    (0x495_359B, &[0x48, 0x8D, 0x77, 0x08]),
    (0x4F6_5BDE, &[0x48, 0x8D, 0x77, 0x08]),
    (0x50E_4BA8, &[0x48, 0x8D, 0x7E, 0x08]),
    (0x527_2FCF, &[0x48, 0x8D, 0x71, 0x08]),
    (0x53E_5BD6, &[0x48, 0x8D, 0x71, 0x08]),
    (0x542_265C, &[0x48, 0x8D, 0x71, 0x08]),
    (
        SLEEP,
        &[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20,
            0x4C, 0x89, 0xC6, 0x48, 0x89, 0xCB,
        ],
    ),
];

pub(super) const LEAD: &[u8] = &[0x4D, 0x89, 0xC1, 0x41, 0x89, 0xD0, 0x48, 0x89, 0xCA];

const LOST: u32 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sleeper {
    thread: u32,
    lock: usize,
    kind: usize,
    seen: (u64, u64),
    still: u32,
    gone: bool,
}

#[derive(Default)]
pub(super) struct Sleepers(Mutex<Vec<Sleeper>>);

impl Sleepers {
    fn list(&self) -> MutexGuard<'_, Vec<Sleeper>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(
        process: *mut c_void,
        from: *const c_void,
        to: *mut c_void,
        bytes: usize,
        read: *mut usize,
    ) -> i32;
}

pub(super) unsafe extern "system" fn sleeps(
    motion: &'static Motion,
    lock: *const AtomicU64,
    permits: u32,
    seen: *mut u64,
) -> u8 {
    // SAFETY: the node whose lock the title is about to sleep on, and a plain question.
    let (kind, thread) = unsafe {
        (
            ((lock as usize - LOCK) as *const usize).read(),
            GetCurrentThreadId(),
        )
    };
    let sleeper = Sleeper {
        thread,
        lock: lock as usize,
        kind,
        seen: (0, u64::MAX),
        still: 0,
        gone: false,
    };
    motion.sleepers.list().push(sleeper);
    // SAFETY: the title's own function, with what the title gives it.
    let slept = unsafe { motion.on_lock(SLEEP)(lock, permits, seen) };
    motion
        .sleepers
        .list()
        .retain(|sleeper| sleeper.thread != thread);
    slept
}

fn word(at: usize) -> Option<u64> {
    let (mut word, mut read) = (0u64, 0);
    // SAFETY: the system checks readability.
    let done = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            at as *const c_void,
            (&raw mut word).cast(),
            8,
            &mut read,
        )
    };
    (done != 0 && read == 8).then_some(word)
}

fn lock_now(sleeper: &Sleeper) -> Option<u64> {
    if word(sleeper.lock - LOCK)? == sleeper.kind as u64 {
        word(sleeper.lock)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    Lost,
    Gone,
}

fn look(
    list: &mut [Sleeper],
    frame: u64,
    lock_now: impl Fn(&Sleeper) -> Option<u64>,
) -> Vec<(Found, Sleeper)> {
    let mut found: Vec<(Found, Sleeper)> = Vec::new();
    for sleeper in list {
        let Some(lock) = lock_now(sleeper) else {
            if !std::mem::replace(&mut sleeper.gone, true) {
                found.push((Found::Gone, *sleeper));
            }
            continue;
        };
        sleeper.still = if sleeper.seen == (lock, frame) {
            sleeper.still + 1
        } else {
            0
        };
        sleeper.seen = (lock, frame);
        if sleeper.still >= LOST && count(lock) < 0 {
            sleeper.still = 0;
            if !found.iter().any(|(_, other)| other.lock == sleeper.lock) {
                found.push((Found::Lost, *sleeper));
            }
        }
    }
    found
}

fn give(motion: &Motion, sleeper: &Sleeper) -> bool {
    let mut seen = sleeper.seen.0;
    // SAFETY: the lock of a live node.
    lock_now(sleeper) == Some(seen)
        && unsafe { motion.on_lock(WAKE)(sleeper.lock as *const AtomicU64, 1, &mut seen) } != 0
}

fn look_after(motion: &'static Motion) {
    static STACKS: AtomicBool = AtomicBool::new(false);
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let found = look(&mut motion.sleepers.list(), rafx_gpu::frame::current(), lock_now);
        for (found, sleeper) in found {
            let (thread, node, kind) = (
                sleeper.thread,
                sleeper.lock - LOCK,
                sleeper.kind.wrapping_sub(motion.base),
            );
            if found == Found::Gone {
                tracing::warn!(
                    thread,
                    node = format_args!("{node:#x}"),
                    kind = format_args!("title+{kind:#x}"),
                    "title guard motion: a thread sleeps on the lock of a node that is gone, and stays asleep"
                );
                continue;
            }
            if !STACKS.swap(true, Relaxed) {
                tracing::warn!(
                    "title guard motion: a node's lock is lost; every thread's stack follows (once a run)"
                );
                rafx_loader::dump_stacks();
            }
            let given = give(motion, &sleeper);
            tracing::warn!(
                thread,
                node = format_args!("{node:#x}"),
                kind = format_args!("title+{kind:#x}"),
                given,
                "title guard motion: nobody gave a node's lock back for {LOST} seconds, so one of its sleepers gets it"
            );
        }
    }
}

pub(super) fn watch(motion: &'static Motion) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("rafx-motion-locks".into())
        .spawn(move || look_after(motion))
        .map(drop)
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::tests::Title;
    use super::*;
    use std::cell::Cell;

    const ONE_SLEEPS: u64 = ((u32::MAX as u64) << 32) | 5;
    const TWO_SLEEP: u64 = ONE_SLEEPS - (1 << 32);
    const KIND: usize = 0xC1A5;

    fn sleeper(thread: u32, lock: usize) -> Sleeper {
        Sleeper {
            thread,
            lock,
            kind: KIND,
            seen: (0, u64::MAX),
            still: 0,
            gone: false,
        }
    }

    fn looks(
        list: &mut [Sleeper],
        times: u32,
        frame: u64,
        lock: u64,
    ) -> Vec<(u32, Found, u32)> {
        let mut found = Vec::new();
        for n in 1..=times {
            found.extend(
                look(list, frame, |_| Some(lock))
                    .into_iter()
                    .map(|(what, whose)| (n, what, whose.thread)),
            );
        }
        found
    }

    #[test]
    fn a_lock_that_nothing_moves_is_lost_once_for_all_that_sleep_on_it() {
        let mut list = [
            sleeper(1, 0x1008),
            sleeper(2, 0x1008),
            sleeper(3, 0x2008),
        ];
        assert_eq!(
            looks(&mut list, 1 + LOST, 9, TWO_SLEEP),
            [(1 + LOST, Found::Lost, 1), (1 + LOST, Found::Lost, 3)]
        );
        assert_eq!(
            looks(&mut list, LOST, 9, TWO_SLEEP),
            [(LOST, Found::Lost, 1), (LOST, Found::Lost, 3)]
        );
    }

    #[test]
    fn a_frame_or_a_move_of_the_lock_starts_again() {
        let mut list = [sleeper(1, 0x1008)];
        for (frame, lock) in [
            (9, ONE_SLEEPS),
            (10, ONE_SLEEPS),
            (10, TWO_SLEEP),
            (11, TWO_SLEEP),
        ] {
            assert!(looks(&mut list, LOST, frame, lock).is_empty());
        }
        assert!(looks(&mut list, 3 * LOST, 11, 0x7F).is_empty());
    }

    #[test]
    fn a_node_that_is_gone_is_told_once_and_its_lock_never_given() {
        let node = [KIND as u64, ONE_SLEEPS];
        let lock = node.as_ptr() as usize + LOCK;
        let there = sleeper(1, lock);
        assert_eq!(lock_now(&there), Some(ONE_SLEEPS));
        let (other, nothing) = (Sleeper { kind: KIND + 1, ..there }, sleeper(2, 0x1008));
        assert_eq!((lock_now(&other), lock_now(&nothing)), (None, None));
        let mut list = [there, other, nothing];
        let found = look(&mut list, 9, lock_now);
        assert_eq!(
            found,
            [
                (Found::Gone, Sleeper { gone: true, ..other }),
                (Found::Gone, Sleeper { gone: true, ..nothing })
            ]
        );
        for _ in 1..LOST {
            assert!(look(&mut list, 9, lock_now).is_empty());
        }
        let found = look(&mut list, 9, lock_now);
        assert_eq!(
            found,
            [(
                Found::Lost,
                Sleeper {
                    seen: (ONE_SLEEPS, 9),
                    ..there
                }
            )],
            "only the one that is there"
        );
    }

    #[test]
    fn a_lost_lock_is_given_once_and_not_if_it_moved() {
        let title = Title::new();
        let lost = Sleeper {
            kind: 0,
            seen: (TWO_SLEEP, 9),
            ..sleeper(1, title.node() + LOCK)
        };
        title.lock().store(TWO_SLEEP, Relaxed);
        assert!(!give(title.motion, &Sleeper { kind: KIND, ..lost }));
        assert!(!give(
            title.motion,
            &Sleeper {
                seen: (ONE_SLEEPS, 9),
                ..lost
            }
        ));
        assert_eq!(title.lock().load(Relaxed), TWO_SLEEP);
        assert!(give(title.motion, &lost));
        assert_eq!(title.lock().load(Relaxed), ONE_SLEEPS);
        assert!(!give(title.motion, &lost));
        assert_eq!(title.lock().load(Relaxed), ONE_SLEEPS);
    }

    thread_local! {
        static SLEEPS_IN: Cell<Option<&'static Motion>> = const { Cell::new(None) };
    }

    #[test]
    fn a_thread_is_on_the_list_while_it_sleeps_at_each_of_the_seven_calls() {
        unsafe extern "system" fn sleep(
            lock: *const AtomicU64,
            permits: u32,
            seen: *mut u64,
        ) -> u8 {
            let list = SLEEPS_IN.get().unwrap().sleepers.list();
            // SAFETY: a plain question.
            let thread = unsafe { GetCurrentThreadId() };
            assert_eq!(
                *list,
                [Sleeper {
                    kind: 0,
                    ..sleeper(thread, lock as usize)
                }]
            );
            // SAFETY: the test's own word.
            unsafe { seen.write(u64::from(permits) + 41) };
            1
        }
        let title = Title::new();
        title.stand_in(SLEEP, sleep as *const ());
        SLEEPS_IN.set(Some(title.motion));
        for at in CALLS {
            title.image.write(at - 4, &[0x48, 0x83, 0xEC, 0x28]);
            title.image.write(at + 5, &[0x48, 0x83, 0xC4, 0x28, 0xC3]);
            let mut seen = 0;
            // SAFETY: the code above, for the lock of the test's node.
            let slept = unsafe {
                let call: super::super::OnLock = std::mem::transmute(title.image.base() + at - 4);
                call(title.lock(), 1, &mut seen)
            };
            assert_eq!((slept, seen), (1, 42), "{at:#x}");
            assert!(title.motion.sleepers.list().is_empty(), "{at:#x}");
        }
    }
}
