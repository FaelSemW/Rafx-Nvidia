//! Waits for frame-pool initialization or frame reset instead of infinite-looping on
//! stale cursor words during startup/heavy spikes.
//! Adapted from `lewisdoesstuff/qfv` (`fixes/frame_pool.rs`, GPL-3.0-or-later).

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Acquire, Ordering::Relaxed};
use std::time::{Duration, Instant};

use super::super::plan::far_jump;
use super::super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "frame-pool-init",
    switch: "RAFX_FIX_FRAME_POOL_INIT",
    class: Class::Fix,
    what: "frame pool waits for init/reset and re-reads cursors",
    plan,
    live: None,
    report: Some(report),
};

const FROM_TOP: usize = 0x3_1F48;
const FROM_TOP_CODE: [u8; 19] = [
    0x48, 0x89, 0xE9,
    0xE8, 0xF0, 0x2B, 0xFD, 0xFF,
    0xCC,
    0x48, 0x89, 0xE9,
    0xE8, 0x57, 0xBB, 0xD6, 0x04,
    0xEB, 0xC3,
];
const FROM_BOTTOM: usize = 0x3_2020;
const FROM_BOTTOM_CODE: [u8; 27] = [
    0x48, 0x8D, 0x0D, 0x81, 0xC4, 0x77, 0x07,
    0xE8, 0x14, 0x2B, 0xFD, 0xFF,
    0xCC,
    0x48, 0x8D, 0x0D, 0x74, 0xC4, 0x77, 0x07,
    0xE8, 0x77, 0xBA, 0xD6, 0x04,
    0xEB, 0xBC,
];
const AGAIN: usize = 0x3_1EB2;
const AGAIN_CODE: [u8; 64] = [
    0x48, 0x8D, 0x0D, 0xE7, 0xC3, 0x77, 0x07,
    0x48, 0x8D, 0x35, 0x50, 0xC4, 0x77, 0x07,
    0x48, 0x89, 0xD8,
    0x49, 0xF7, 0xF0,
    0x42, 0x8B, 0x1C, 0xA1,
    0x4A, 0x03, 0x1C, 0xE6,
    0x48, 0x8D, 0x0D, 0xFB, 0xC2, 0x77, 0x07,
    0x48, 0x89, 0xC7,
    0x4B, 0x8D, 0x04, 0x64,
    0x48, 0x2B, 0x1C, 0xC1,
    0x48, 0x8D, 0x05, 0x59, 0xC4, 0x77, 0x07,
    0x4E, 0x8B, 0x34, 0xE0,
    0x40, 0x84, 0xED,
    0x0F, 0x84, 0xE1, 0x00,
];

const CURSORS: usize = 0x77A_E340;
const BASES: usize = 0x77A_E310;
const POOLS: usize = 6;
const SET_UP: Duration = Duration::from_secs(30);
const FULL: Duration = Duration::from_secs(2);
const NAP: Duration = Duration::from_millis(1);

static SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("frame pool's figures", AGAIN, &AGAIN_CODE)?;
    let mut thunk = vec![0x4C, 0x89, 0xE1];
    thunk.extend(far_jump(wait as *const () as usize));
    let thunk = d.place(&thunk);
    let new_top = wait_and_again(d, "frame pool, from the top", FROM_TOP, thunk, &[])?;
    d.code("frame pool, from the top", FROM_TOP, &FROM_TOP_CODE, &new_top)?;
    let new_bot = wait_and_again(d, "frame pool, from the bottom", FROM_BOTTOM, thunk, &[0x31, 0xED])?;
    d.code("frame pool, from the bottom", FROM_BOTTOM, &FROM_BOTTOM_CODE, &new_bot)?;
    Ok("waits, then reads pool again".into())
}

fn wait_and_again(d: &Draft, what: &'static str, at: usize, thunk: usize, more: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut c = vec![0xE8];
    c.extend(d.rel32(what, at + 5, thunk)?);
    c.extend(more);
    c.extend([0x48, 0x89, 0xFB, 0x31, 0xD2, 0x44, 0x8D, 0x42, 0x01, 0xE9]);
    let end = at + c.len() + 4;
    c.extend(d.rel32(what, end, d.image.base + AGAIN)?);
    Ok(c)
}

fn report() -> String {
    let n = |i: usize| SEEN[i].load(Relaxed);
    format!("init_waits={} full_retries={} longest_ms={}", n(0), n(1), n(2) / 1000)
}

fn is_set_up(cursor: u64, base: u64) -> bool {
    cursor != 0 && base != 0
}

#[derive(Clone, Copy)]
struct Trying {
    since: Instant,
    last: Instant,
}

impl Trying {
    fn on(before: Option<Trying>, now: Instant) -> Trying {
        let since = before.filter(|t| now.duration_since(t.last) < 50 * NAP).map_or(now, |t| t.since);
        Trying { since, last: now }
    }

    fn long(&self) -> Duration {
        self.last.duration_since(self.since)
    }
}

thread_local!(static TRYING: Cell<Option<Trying>> = const { Cell::new(None) });

extern "win64" fn wait(pool: usize) {
    let pool = pool.min(POOLS - 1);
    let word = |at: usize| unsafe { (*(title(at + 8 * pool) as *const AtomicU64)).load(Acquire) };
    let ready = || is_set_up(word(CURSORS), word(BASES));
    let began = Instant::now();
    let waited = if ready() {
        SEEN[1].fetch_add(1, Relaxed);
        let t = Trying::on(TRYING.get(), began);
        TRYING.set(Some(t));
        if t.long() > FULL {
            trap(pool, "is full and stays full");
        }
        std::thread::sleep(NAP);
        t.long()
    } else {
        SEEN[0].fetch_add(1, Relaxed);
        while !ready() {
            if began.elapsed() > SET_UP {
                trap(pool, "was never set up");
                break;
            }
            std::thread::sleep(NAP);
        }
        std::thread::sleep(NAP);
        began.elapsed()
    };
    SEEN[2].fetch_max(waited.as_micros() as u64, Relaxed);
}

fn trap(pool: usize, why: &str) {
    tracing::error!("title fix {}: frame pool {pool} {why}", HOOK.name);
    #[cfg(target_arch = "x86_64")]
    unsafe {
        std::arch::asm!("int3")
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_needs_its_cursor_and_its_base() {
        assert!(!is_set_up(0, 0) && !is_set_up(1 << 32, 0) && !is_set_up(0, 1));
        assert!(is_set_up(0x40_0000 << 32, 0x1000));
    }

    #[test]
    fn tries_in_a_row_add_up_and_a_pause_starts_again() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut t = Trying::on(None, t0);
        for i in 1..=2_100 {
            t = Trying::on(Some(t), ms(i));
        }
        assert!(t.long() > FULL);
        assert_eq!(Trying::on(Some(t), ms(2_200)).long(), Duration::ZERO);
    }
}
