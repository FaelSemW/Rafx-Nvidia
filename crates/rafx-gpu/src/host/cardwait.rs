use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Off,
    Report,
    Watchdog,
}

pub(super) fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(
        || match std::env::var("RAFX_CARD_WAIT").as_deref().map(str::trim) {
            Ok("0" | "off") => Mode::Off,
            Ok("report") => Mode::Report,
            _ => Mode::Watchdog,
        },
    )
}

/// `RAFX_CARD_WAIT_BOUND_S`, where it is set.
fn asked_bound() -> Option<u64> {
    static ASKED: OnceLock<Option<u64>> = OnceLock::new();
    *ASKED.get_or_init(|| {
        std::env::var("RAFX_CARD_WAIT_BOUND_S")
            .ok()
            .and_then(|v| v.trim().parse().ok())
    })
}

/// Seconds a card wait may stand with no host-queue progress: `RAFX_CARD_WAIT_BOUND_S`
/// when set (`0`: unbounded); otherwise 30 s, or [`crate::stall::MOST_S`] (120 s)
/// while card memory is full and WDDM is paging.
fn bound_of(asked: Option<u64>, memory_full: bool) -> Option<u64> {
    let seconds = asked.unwrap_or(if memory_full { crate::stall::MOST_S } else { 30 });
    (seconds != 0).then_some(seconds)
}

/// What the last look at a wait finds once its bound is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Look {
    Moved,
    Finished,
    Stands,
}

/// The time a wait has stood in 1 s slices where queues did not advance and
/// the system did not sleep/pause across slices.
#[derive(Default)]
struct Stood {
    all: u64,
    still: u64,
    full: bool,
    reached: Option<[u64; 2]>,
}

impl Stood {
    const GAP: Duration = Duration::from_secs(3);

    fn bound(&mut self, asked: Option<u64>, full: bool) -> Option<u64> {
        self.full |= full;
        bound_of(asked, self.full)
    }

    fn slice(&mut self, took: Duration, reached: [u64; 2], bound: Option<u64>) -> bool {
        if self.moved(took, reached) {
            return false;
        }
        self.all += 1;
        self.still += 1;
        bound.is_some_and(|bound| self.still >= bound)
    }

    fn last_look(
        &mut self,
        took: Duration,
        reached: [u64; 2],
        finished: impl FnOnce() -> bool,
    ) -> Look {
        if self.moved(took, reached) {
            Look::Moved
        } else if finished() {
            Look::Finished
        } else {
            Look::Stands
        }
    }

    fn moved(&mut self, took: Duration, reached: [u64; 2]) -> bool {
        let went_on = self
            .reached
            .replace(reached)
            .is_some_and(|before| before != reached);
        let moved = went_on || took >= Self::GAP;
        if moved {
            self.still = 0;
            self.full = false;
        }
        moved
    }
}

fn signalled(event: HANDLE, ms: u32, what: &str) -> bool {
    // SAFETY: the caller owns `event` for the duration of `wait`.
    match unsafe { WaitForSingleObject(event, ms) } {
        WAIT_OBJECT_0 => true,
        WAIT_TIMEOUT => false,
        other => super::fail(format_args!("card wait for {what} failed ({:#x})", other.0)),
    }
}

/// Waits in one-second slices so removal and a stuck GPU are recognized
/// before the title's own watchdog times out, while allowing overloaded VRAM
/// submissions up to 120 s when queues advance or card memory is full.
pub(super) fn wait(event: HANDLE, what: &str, on_slow: impl FnOnce()) {
    let mode = mode();
    let start = Instant::now();
    let slice = if mode == Mode::Watchdog { 1000 } else { INFINITE };
    let mut on_slow = Some(on_slow);
    let mut stood = Stood::default();
    let mut seen = start;
    let mut took = || {
        let now = Instant::now();
        now - std::mem::replace(&mut seen, now)
    };
    while !signalled(event, slice, what) {
        let Some(host) = super::host() else {
            continue;
        };
        // SAFETY: a plain query on the live device.
        if unsafe { host.device.GetDeviceRemovedReason() }.is_err() {
            super::fail(format_args!(
                "host GPU device removed while waiting for {what}"
            ));
        }
        // SAFETY: plain queries of our own fences.
        let reached = host.fences.each_ref().map(|f| unsafe { f.GetCompletedValue() });
        let bound = stood.bound(asked_bound(), crate::stall::memory_full());
        let stands = stood.slice(took(), reached, bound);
        if stood.all >= 5
            && let Some(on_slow) = on_slow.take()
        {
            on_slow();
        }
        if !stands {
            continue;
        }
        // SAFETY: plain queries of our own fences.
        let reached_now = host.fences.each_ref().map(|f| unsafe { f.GetCompletedValue() });
        match stood.last_look(took(), reached_now, || signalled(event, 0, what)) {
            Look::Moved => continue,
            Look::Finished => break,
            Look::Stands => {
                let context = format!(
                    "card wait for {what} exceeded RAFX_CARD_WAIT_BOUND_S after {} s, submissions started {}, finished {}",
                    stood.all,
                    super::started(),
                    super::finished(),
                );
                crate::stall::say(&context);
                super::fail(format_args!("{context}"));
            }
        }
    }
    let elapsed = start.elapsed();
    if elapsed >= Duration::from_secs(1) {
        tracing::warn!(what, ms = elapsed.as_millis() as u64, "card wait ended");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bound_extends_to_patience_limit_only_when_memory_is_full() {
        assert_eq!(bound_of(None, false), Some(30));
        assert_eq!(bound_of(None, true), Some(crate::stall::MOST_S));
        assert_eq!(bound_of(Some(0), true), None);
        assert_eq!(bound_of(Some(45), false), Some(45));
    }

    #[test]
    fn stood_tracks_still_slices_and_resets_when_queues_advance() {
        let mut stood = Stood::default();
        let one_s = Duration::from_secs(1);
        for _ in 0..29 {
            let b = stood.bound(None, false);
            assert!(!stood.slice(one_s, [10, 5], b));
        }
        // Queue progress resets the stalled counter.
        let b = stood.bound(None, false);
        assert!(!stood.slice(one_s, [11, 5], b));
        assert_eq!(stood.still, 0);

        // Full memory latches the extended 120 s patience window until progress happens.
        let b = stood.bound(None, true);
        assert_eq!(b, Some(120));
        for _ in 0..119 {
            assert!(!stood.slice(one_s, [11, 5], b));
        }
        assert!(stood.slice(one_s, [11, 5], b));
    }
}
