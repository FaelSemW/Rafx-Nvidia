// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from sanzaru-js/Bedrock (`crates/larp-gpu/src/frame/darkcap.rs`, GPL-3.0-or-later).

//! Caps dark/loading frames that draw no world (`RAFX_DARK_CAP`, default 240 FPS).
//!
//! While the screen is black (respawn, fast travel, load transition), the title
//! draws almost nothing and spins at 600-890 FPS if uncapped, starving DStorage
//! and pipeline threads on mid-core CPUs. Capping dark flip waits to 240 FPS
//! frees CPU time for streaming/warming (`draw::dark::until`) without slowing
//! gameplay or lower title caps.
//!
//! `RAFX_DARK_CAP=0` disables the cap; a number >= 30 sets another FPS target.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

const NAME: &str = "RAFX_DARK_CAP";
const USUAL: u32 = 240;
const LEAST: u32 = 30;
const WORTH_A_LINE: u32 = 60;

fn enabled() -> bool {
    crate::enabled_by_default(NAME)
}

fn parse(asked: Option<&str>) -> u32 {
    asked
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|&fps| fps >= LEAST)
        .unwrap_or(USUAL)
}

fn least_time() -> Duration {
    static TIME: OnceLock<Duration> = OnceLock::new();
    *TIME.get_or_init(|| super::fps_to_interval(parse(std::env::var(NAME).ok().as_deref())))
}

struct Dark {
    began: Option<Instant>,
    released: Option<Instant>,
    frames: u32,
    held: Duration,
}

const NOTHING: Dark = Dark {
    began: None,
    released: None,
    frames: 0,
    held: Duration::ZERO,
};

static DARK: Mutex<Dark> = Mutex::new(NOTHING);
static ANY: AtomicBool = AtomicBool::new(false);

fn lock() -> MutexGuard<'static, Dark> {
    DARK.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Dark {
    fn hold(&mut self, wait: &mut Duration, time: Duration, now: Instant, limit: Duration) {
        self.began = self.began.or(Some(now));
        self.frames = self.frames.saturating_add(1);
        let Some(released) = self.released else {
            return;
        };
        let target = time.saturating_sub(now.saturating_duration_since(released));
        let next = (*wait).max(target).min(limit);
        self.held += next.saturating_sub(*wait);
        *wait = next;
    }
}

/// Extends `wait` (never past `limit`) on blocking flip waits that show no world.
pub(super) fn hold(wait: &mut Duration, interval: Duration, limit: Duration, now: Instant) -> bool {
    let time = least_time();
    if interval >= time {
        return false;
    }
    if !enabled() || !crate::draw::world_gone() {
        if ANY.load(Relaxed) {
            over(now);
        }
        return false;
    }
    if limit < *wait {
        return false;
    }
    lock().hold(wait, time, now, limit);
    true
}

pub(super) fn released(now: Instant) {
    lock().released = Some(now);
    ANY.store(true, Relaxed);
}

#[cold]
#[inline(never)]
fn over(now: Instant) {
    ANY.store(false, Relaxed);
    let dark = std::mem::replace(&mut *lock(), NOTHING);
    if dark.frames < WORTH_A_LINE {
        return;
    }
    tracing::info!(
        frames = dark.frames,
        ms = dark
            .began
            .map_or(0, |began| now.saturating_duration_since(began).as_millis() as u64),
        held_ms = dark.held.as_millis() as u64,
        "frames without the world (RAFX_DARK_CAP): over"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn the_pace_is_240_unless_a_number_from_30_up_is_asked_for() {
        for usual in [None, Some(""), Some("1"), Some("on"), Some("29"), Some("-60"), Some("240")] {
            assert_eq!(parse(usual), 240, "{usual:?}");
        }
        assert_eq!(
            [Some("30"), Some(" 120 "), Some("500")].map(parse),
            [30, 120, 500]
        );
    }

    #[test]
    fn dark_hold_caps_fast_frames_without_exceeding_timeout_or_holding_slow_ones() {
        let time = super::super::fps_to_interval(USUAL);
        let us = Duration::from_micros;
        let start = Instant::now();
        let mut dark = NOTHING;
        let mut now = start;

        // First frame establishes release timestamp without stalling.
        let mut wait = Duration::ZERO;
        dark.hold(&mut wait, time, now, MS * 100);
        assert_eq!(wait, Duration::ZERO);
        dark.released = Some(now);

        // Quick 400us frame is held to ~4.167ms interval.
        now += us(400);
        let mut wait = Duration::ZERO;
        dark.hold(&mut wait, time, now, MS * 100);
        assert_eq!(wait, time - us(400));
        assert!(dark.held > Duration::ZERO);
        now += wait;
        dark.released = Some(now);

        // Frame already slower than 240 FPS (5ms) is untouched.
        let held_before = dark.held;
        now += MS * 5;
        let mut wait = Duration::ZERO;
        dark.hold(&mut wait, time, now, MS * 100);
        assert_eq!(wait, Duration::ZERO);
        assert_eq!(dark.held, held_before);
        dark.released = Some(now);

        // Never past caller's timeout limit.
        now += us(500);
        let mut wait = Duration::ZERO;
        dark.hold(&mut wait, time, now, MS * 2);
        assert_eq!(wait, MS * 2);
    }
}
