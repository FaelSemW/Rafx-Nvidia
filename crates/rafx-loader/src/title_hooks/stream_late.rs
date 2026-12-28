//! Opt-in streaming-thread boost (`RAFX_HOOK_STREAM_LATE=1`): raises the title's
//! streaming thread to `THREAD_PRIORITY_HIGHEST` whenever a pass exceeds 60 ms so
//! it is not starved on 6-core CPUs, then restores the title's priority afterwards.
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-loader/src/title_hooks/stream_late.rs`,
//! GPL-3.0-or-later).

use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicU32, AtomicU64,
    Ordering::{Relaxed, SeqCst},
};
use std::time::{Duration, Instant};

use super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "stream-late",
    switch: "RAFX_HOOK_STREAM_LATE",
    class: Class::Tier,
    what: "late passes of the streaming thread run at job-thread priority",
    plan,
    live: Some(&LIVE),
    report: Some(report),
};

static LIVE: AtomicBool = AtomicBool::new(true);

const TICK: (usize, [u8; 5]) = (0x259_324F, [0xE8, 0xAC, 0xF8, 0xC1, 0xFD]);
const TICK_FN: usize = 0x1B_2B00;
const LATE_MS: u64 = 60;
const LOOK: Duration = Duration::from_millis(8);
const RAISED: i32 = 2;

struct Streamer<T: Level> {
    level: T,
    began: AtomicU64,
    raised: AtomicBool,
    own: AtomicI32,
}

trait Level {
    fn get(&self) -> Option<i32>;
    fn set(&self, level: i32) -> bool;
}

impl<T: Level> Streamer<T> {
    fn new(level: T) -> Self {
        let own = level.get().unwrap_or(RAISED);
        Streamer {
            level,
            began: AtomicU64::new(0),
            raised: AtomicBool::new(false),
            own: AtomicI32::new(own),
        }
    }

    fn next(&self, now: u64) -> (u64, bool) {
        let began = self.began.swap(now, SeqCst);
        let raised = self.raised.swap(false, SeqCst);
        if raised {
            self.back();
        } else if let Some(l) = self.level.get() {
            self.own.store(l, SeqCst);
        }
        (if began == 0 { 0 } else { now.saturating_sub(began) }, raised)
    }

    fn back(&self) {
        if self.level.get() == Some(RAISED) {
            self.level.set(self.own.load(SeqCst));
        }
    }

    fn look(&self, now: u64, late: u64) -> bool {
        let began = self.began.load(SeqCst);
        if began == 0
            || now.saturating_sub(began) < late
            || self.own.load(SeqCst) >= RAISED
            || self.raised.swap(true, SeqCst)
        {
            return false;
        }
        if !self.level.set(RAISED) {
            self.raised.store(false, SeqCst);
            return false;
        }
        if self.began.load(SeqCst) != began {
            self.raised.store(false, SeqCst);
            self.back();
            return false;
        }
        true
    }
}

const EDGES_MS: [u64; 9] = [4, 8, 16, 33, 66, 133, 266, 533, 1066];

struct Passes {
    buckets: [AtomicU64; EDGES_MS.len() + 1],
    us: AtomicU64,
    square: AtomicU64,
    most: AtomicU64,
    raised: AtomicU32,
}

static PASSES: Passes = Passes {
    buckets: [const { AtomicU64::new(0) }; EDGES_MS.len() + 1],
    us: AtomicU64::new(0),
    square: AtomicU64::new(0),
    most: AtomicU64::new(0),
    raised: AtomicU32::new(0),
};

impl Passes {
    fn add(&self, us: u64, raised: bool) {
        let at = EDGES_MS.partition_point(|e| *e <= us / 1000);
        self.buckets[at].fetch_add(1, Relaxed);
        self.us.fetch_add(us, Relaxed);
        self.square.fetch_add((us / 100) * (us / 100) / 100, Relaxed);
        self.most.fetch_max(us, Relaxed);
        self.raised.fetch_add(u32::from(raised), Relaxed);
    }

    fn take(&self) -> String {
        let n: Vec<u64> = self.buckets.iter().map(|b| b.swap(0, Relaxed)).collect();
        let all: u64 = n.iter().sum();
        let ms = self.us.swap(0, Relaxed) as f64 / 1000.0;
        let square = self.square.swap(0, Relaxed) as f64;
        let most = self.most.swap(0, Relaxed) / 1000;
        let raised = self.raised.swap(0, Relaxed);
        if all == 0 || ms == 0.0 {
            return "no pass".into();
        }
        let edge = |pct: u64| {
            let mut seen = 0;
            let at = n.iter().position(|c| {
                seen += c;
                seen * 100 >= all * pct
            });
            match at.and_then(|i| EDGES_MS.get(i)) {
                Some(e) => format!("<={e}"),
                None => format!(">{}", EDGES_MS[EDGES_MS.len() - 1]),
            }
        };
        format!(
            "passes={all} mean/p50/p90/max={:.1}/{}/{}/{most} ms, raised={raised}, wait~{:.0} ms",
            ms / all as f64,
            edge(50),
            edge(90),
            square / ms / 2.0
        )
    }
}

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.retarget("the streaming thread's mip pass", TICK.0, TICK.1, tick as *const () as usize)?;
    Ok(format!("after {LATE_MS} ms"))
}

fn report() -> String {
    PASSES.take()
}

fn micros() -> u64 {
    static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_micros() as u64 + 1
}

extern "win64" fn tick() {
    let run: extern "win64" fn() = unsafe { std::mem::transmute(title(TICK_FN)) };
    run();
    static THREAD: std::sync::OnceLock<Option<Streamer<os::Thread>>> = std::sync::OnceLock::new();
    let Some(s) = THREAD.get_or_init(|| Some(Streamer::new(os::Thread::this()?))) else {
        return;
    };
    let (took, raised) = s.next(micros());
    if took != 0 {
        PASSES.add(took, raised);
    }
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("rafx-stream-late".into())
            .spawn(move || {
                os::watch_level();
                loop {
                    std::thread::sleep(LOOK);
                    if LIVE.load(Relaxed) {
                        s.look(micros(), LATE_MS * 1000);
                    }
                }
            });
    });
}

#[cfg(windows)]
mod os {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, GetThreadPriority, OpenThread, SetThreadPriority,
        THREAD_PRIORITY_TIME_CRITICAL, THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION,
    };

    pub struct Thread(usize);

    impl Thread {
        pub fn this() -> Option<Thread> {
            let h = unsafe {
                OpenThread(THREAD_QUERY_INFORMATION | THREAD_SET_INFORMATION, 0, GetCurrentThreadId())
            };
            (!h.is_null()).then_some(Thread(h as usize))
        }
    }

    impl super::Level for Thread {
        fn get(&self) -> Option<i32> {
            let p = unsafe { GetThreadPriority(self.0 as _) };
            (p != i32::MAX).then_some(p)
        }

        fn set(&self, level: i32) -> bool {
            unsafe { SetThreadPriority(self.0 as _, level) != 0 }
        }
    }

    pub fn watch_level() {
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(AtomicI32);
    impl Level for Fake {
        fn get(&self) -> Option<i32> { Some(self.0.load(Relaxed)) }
        fn set(&self, level: i32) -> bool { self.0.store(level, Relaxed); true }
    }

    #[test]
    fn a_late_pass_is_raised_once_and_restored() {
        let s = Streamer::new(Fake(AtomicI32::new(-1)));
        assert!(!s.look(900_000, 60_000));
        assert_eq!(s.next(1_000_000), (0, false));
        assert!(s.look(1_060_000, 60_000));
        assert_eq!(s.level.get(), Some(RAISED));
        assert_eq!(s.next(1_100_000), (100_000, true));
        assert_eq!(s.level.get(), Some(-1));
    }
}
