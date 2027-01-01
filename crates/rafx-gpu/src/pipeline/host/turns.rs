//! Process-wide and per-PSO serialization of `SetPipelineState` (`RAFX_PSO_TURNS_ONE`).
//!
//! Adapted from Bedrock (`crates/larp-gpu/src/pipeline/turns.rs`, GPL-3.0-or-later).
//!
//! Modern NVIDIA drivers (`nvwgf2umx.dll`) can fast-fail (`0xC0000409`) when
//! multiple command-list threads call `SetPipelineState` concurrently while
//! recompiled/cold PSO versions are installed, even across unrelated PSOs.
//! Serializing cold or rested (`>= 1000 us` since last bind) PSO binds plus our
//! own internal pass binds avoids the concurrent driver mutation at minimal CPU cost
//! (~0.1 FPS), while preserving exact GPU workload and submission ordering.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::time::Instant;

fn env_switch(name: &str, default: bool) -> bool {
    match std::env::var(name).ok().as_deref().map(str::trim) {
        Some(v) if v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false") || v.eq_ignore_ascii_case("no") => {
            false
        }
        Some(v) if !v.is_empty() => true,
        _ => default,
    }
}

fn every_enabled() -> bool {
    static EVERY: OnceLock<bool> = OnceLock::new();
    *EVERY.get_or_init(|| env_switch("RAFX_PSO_TURNS_EVERY", false))
}

fn patient_enabled() -> bool {
    static PATIENT: OnceLock<bool> = OnceLock::new();
    *PATIENT.get_or_init(|| env_switch("RAFX_PSO_TURNS_PATIENT", true))
}

/// Process-wide turn mutex on its own 128-byte cache-line allocation to avoid
/// false sharing across threads.
#[repr(align(128))]
struct Turn(Mutex<()>);

static TURN: Turn = Turn(Mutex::new(()));

const TRIES: u32 = 48;
const PAUSES: u32 = 4;
const PATIENCE: u32 = 12;

static MET: AtomicU64 = AtomicU64::new(0);
static SLEPT: AtomicU64 = AtomicU64::new(0);
static WAITED: AtomicU64 = AtomicU64::new(0);
static RESTED: AtomicU64 = AtomicU64::new(0);

/// Presented frame counter starting at `1`.
static FRAME: AtomicU32 = AtomicU32::new(1);

/// Advances the bind-turn frame counter once per presented frame.
pub(crate) fn frame() {
    FRAME.fetch_add(1, Relaxed);
}

/// Whether the PSO first bound at frame `since` (`0` = unset) has settled past
/// `RAFX_PSO_TURNS_YOUNG` frames (`0` = never expires).
#[inline]
pub(crate) fn settled(since: &AtomicU32) -> bool {
    static YOUNG: OnceLock<u32> = OnceLock::new();
    let young = *YOUNG.get_or_init(|| {
        std::env::var("RAFX_PSO_TURNS_YOUNG")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    });
    young != 0 && older(since, FRAME.load(Relaxed), young)
}

fn older(since: &AtomicU32, now: u32, young: u32) -> bool {
    match since.load(Relaxed) {
        0 => {
            since.store(now, Relaxed);
            false
        }
        first => now.wrapping_sub(first) > young,
    }
}

/// Whether process-wide bind serialization for cold/rested/internal binds is enabled.
#[inline(always)]
pub(crate) fn on() -> bool {
    static ONE: OnceLock<bool> = OnceLock::new();
    *ONE.get_or_init(|| env_switch("RAFX_PSO_TURNS_ONE", true))
}

/// Default pause window (1 ms) after which a PSO bind takes the global turn.
const REST_US: u64 = 1000;

/// Returns the configured rest threshold in TSC ticks if rested-only gating is active.
#[inline]
pub(crate) fn pause() -> Option<u64> {
    static PAUSE: OnceLock<u64> = OnceLock::new();
    let pause = *PAUSE.get_or_init(|| {
        let us: u64 = std::env::var("RAFX_PSO_TURNS_PAUSE_US")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(REST_US);
        if us == 0 { 0 } else { us * super::cycles_per_us() }
    });
    (pause != 0 && !every_enabled()).then_some(pause)
}

/// Current processor timestamp counter.
#[inline(always)]
pub(crate) fn now() -> u64 {
    // SAFETY: `rdtsc` is present on all x86-64 hosts supported by RAFx.
    unsafe { std::arch::x86_64::_rdtsc() }
}

/// Whether at least `pause` ticks elapsed since `last` (`0` = never bound).
#[inline]
pub(crate) fn rested(last: u64, now: u64, pause: u64) -> bool {
    let is_rested = last == 0 || now.saturating_sub(last) >= pause;
    if is_rested {
        RESTED.fetch_add(1, Relaxed);
    }
    is_rested
}

/// Runs `bind` under the process-wide turn mutex.
#[inline]
pub(crate) fn alone<R>(bind: impl FnOnce() -> R) -> R {
    let _turn = TURN.take();
    bind()
}

/// Runs `bind` under the global turn when process-wide serialization is enabled;
/// used for internal RAFx compute/graphics passes.
#[inline]
pub(crate) fn ours<R>(bind: impl FnOnce() -> R) -> R {
    if on() { alone(bind) } else { bind() }
}

/// Logs per-frame contention statistics for global bind turns if any waited.
pub(crate) fn line(frames: f64) {
    let [met, slept, waited, rested] =
        [&MET, &SLEPT, &WAITED, &RESTED].map(|count| count.swap(0, Relaxed) as f64 / frames);
    if rested != 0.0 {
        tracing::info!(
            "binds after a pause taking global turn (RAFX_PSO_TURNS_PAUSE_US), per frame: {rested:.1}"
        );
    }
    if met != 0.0 {
        tracing::info!(
            "binds that waited for another pipeline (RAFX_PSO_TURNS_ONE), per frame: {met:.1}, {slept:.2} asleep, {:.1} us total",
            waited / 1000.0,
        );
    }
}

impl Turn {
    #[inline(always)]
    fn take(&self) -> MutexGuard<'_, ()> {
        match self.quick() {
            Some(turn) => turn,
            None => self.wait(),
        }
    }

    #[inline(always)]
    fn quick(&self) -> Option<MutexGuard<'_, ()>> {
        match self.0.try_lock() {
            Ok(turn) => Some(turn),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    #[cold]
    #[inline(never)]
    fn wait(&self) -> MutexGuard<'_, ()> {
        let since = Instant::now();
        let turn = self.spin().unwrap_or_else(|| {
            SLEPT.fetch_add(1, Relaxed);
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        });
        MET.fetch_add(1, Relaxed);
        WAITED.fetch_add(since.elapsed().as_nanos() as u64, Relaxed);
        turn
    }

    fn spin(&self) -> Option<MutexGuard<'_, ()>> {
        let tries = if patient_enabled() { TRIES * PATIENCE } else { TRIES };
        (0..tries).find_map(|_| {
            (0..PAUSES).for_each(|_| std::hint::spin_loop());
            self.quick()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::time::Duration;

    #[test]
    fn pso_takes_turn_for_configured_frame_window_after_first_bind() {
        let since = AtomicU32::new(0);
        assert!(!older(&since, 7, 100));
        assert_eq!(since.load(Relaxed), 7);
        assert!(!older(&since, 107, 100));
        assert!(older(&since, 108, 100));
        assert_eq!(since.load(Relaxed), 7);
    }

    #[test]
    fn only_bind_after_pause_is_rested() {
        assert!(rested(0, 5, 1000));
        assert!(!rested(10_000, 10_999, 1000));
        assert!(rested(10_000, 11_000, 1000));
        assert!(!rested(10_000, 9_990, 1000));
        let from = now();
        std::thread::sleep(Duration::from_millis(2));
        assert!(rested(from, now(), super::super::cycles_per_us() * 1000));
    }

    #[test]
    fn no_two_binds_run_at_once() {
        let (inside, most, ran) = (&AtomicUsize::new(0), &AtomicUsize::new(0), &AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for thread in 0..8 {
                scope.spawn(move || {
                    for bind in 0..400 {
                        alone(|| {
                            most.fetch_max(inside.fetch_add(1, SeqCst) + 1, SeqCst);
                            if (thread * 31 + bind) % 97 == 0 {
                                std::thread::sleep(Duration::from_micros(300));
                            } else {
                                std::hint::spin_loop();
                            }
                            inside.fetch_sub(1, SeqCst);
                            ran.fetch_add(1, SeqCst);
                        });
                    }
                });
            }
        });
        assert_eq!(most.load(SeqCst), 1);
        assert_eq!(ran.load(SeqCst), 8 * 400);
    }

    #[test]
    fn waiting_thread_sleeps_wakes_and_releases_turn() {
        let turn = &Turn(Mutex::new(()));
        let held = turn.take();
        let before = SLEPT.load(SeqCst);
        std::thread::scope(|scope| {
            let waiting = scope.spawn(move || drop(turn.take()));
            while SLEPT.load(SeqCst) == before {
                std::thread::yield_now();
            }
            drop(held);
            waiting.join().unwrap();
        });
        assert!(turn.quick().is_some());
    }

    #[test]
    fn panicked_bind_keeps_turn_usable() {
        let turn = Turn(Mutex::new(()));
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _held = turn.take();
            panic!("intended test panic")
        }));
        assert!(panicked.is_err());
        drop(turn.take());
        assert!(turn.quick().is_some());
    }

    #[test]
    fn turn_keeps_128_byte_cache_line_alignment() {
        assert_eq!((size_of::<Turn>(), align_of::<Turn>()), (128, 128));
        assert_eq!(ours(|| 7), 7);
    }
}
