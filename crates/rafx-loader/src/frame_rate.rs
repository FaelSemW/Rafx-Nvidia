//! Title frame-rate and simulation-step overrides (adapted from `lewisdoesstuff/qfv`
//! `crates/victory-loader/src/frame_rate.rs`, GPL-3.0-or-later).
//!
//! Xbox builds of this title read their frame-rate cap from the display
//! settings block and enforce a minimum simulation step in the frame timer.
//! When `RAFX_FPS` (or `RAFX_FRAME_RATE` / `RAFX_TITLE_FPS`) requests a rate
//! different from the console cap, these verified sites replace both the
//! two settings loads and the frame-timer cap/simulation-step register while
//! keeping the game clock accurate (`uncapped`/`unlimited` uses a `1000 Hz`
//! simulation step so delta-time calculations stay bounded).

use std::sync::atomic::{AtomicBool, Ordering};

/// One verified patch location in `game_scarlett_master.exe` (1.0.2.1).
struct Site {
    at: usize,
    kind: Kind,
    len: usize,
    hash: &'static str,
}

#[derive(Clone, Copy)]
enum Kind {
    Load,
    SimRate,
}

const SITES: [Site; 3] = [
    Site {
        at: 0x1e0fc62,
        kind: Kind::Load,
        len: 56,
        hash: "cd1788fdbef9991dd4f69d96f68c438bd9b739b149e532c4839db140f95ad6e7",
    },
    Site {
        at: 0x224359a,
        kind: Kind::Load,
        len: 58,
        hash: "dbf806417dd47b8d671825844b93516843e04d5c43cc3bc157cd473d9b905e50",
    },
    Site {
        at: 0x2241fdb,
        kind: Kind::SimRate,
        len: 25,
        hash: "8f23569c5501b2bf3c68aab953ce563647a47e6d2c872e4273b51a9d7f2365f1",
    },
];

static PATCHED: AtomicBool = AtomicBool::new(false);

/// Returns whether [`apply_asked`] patched the title's frame-rate sites.
pub fn active() -> bool {
    PATCHED.load(Ordering::Relaxed)
}

/// Parses a frame-rate override string (`None` = leave title untouched,
/// `Some(0)` = uncapped, `Some(1..=1000)` = target FPS).
pub fn parse_rate(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "0"
        || trimmed.eq_ignore_ascii_case("title")
        || trimmed.eq_ignore_ascii_case("default")
    {
        return None;
    }
    if trimmed.eq_ignore_ascii_case("unlimited") || trimmed.eq_ignore_ascii_case("uncapped") {
        return Some(0);
    }
    trimmed
        .parse::<u32>()
        .ok()
        .filter(|&fps| fps > 0)
        .map(|fps| fps.clamp(1, 1000))
}

fn asked() -> Option<u32> {
    if let Ok(title_fps) = std::env::var("RAFX_TITLE_FPS") {
        let trimmed = title_fps.trim();
        if trimmed.eq_ignore_ascii_case("off") || trimmed.eq_ignore_ascii_case("false") {
            return None;
        }
        if !trimmed.is_empty() {
            return parse_rate(trimmed);
        }
    }
    for var in ["RAFX_FPS", "RAFX_FRAME_RATE"] {
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            return parse_rate(&val);
        }
    }
    None
}

fn encode_patch(kind: Kind, rate: u32) -> [u8; 7] {
    match kind {
        Kind::Load => {
            let [r0, r1, r2, r3] = rate.to_le_bytes();
            [0xb8, r0, r1, r2, r3, 0x90, 0]
        }
        Kind::SimRate => {
            let sim = if rate == 0 { 1000 } else { rate };
            let [s0, s1, s2, s3] = sim.to_le_bytes();
            [0xb8, s0, s1, s2, s3, 0xeb, 0x0d]
        }
    }
}

fn patch_len(kind: Kind) -> usize {
    match kind {
        Kind::Load => 6,
        Kind::SimRate => 7,
    }
}

/// Applies the requested title frame-rate and simulation-step override before
/// title threads begin running.
///
/// # Safety
/// `base` must point to the mapped title image of at least `size` bytes, and no
/// title thread may be executing inside the patched functions yet.
pub unsafe fn apply_asked(base: usize, size: usize) {
    let Some(rate) = asked() else {
        return;
    };
    let mut plans = Vec::with_capacity(SITES.len());
    for site in &SITES {
        let Some(end) = site.at.checked_add(site.len) else {
            return;
        };
        if end > size {
            tracing::warn!(
                at = format_args!("{:#x}", site.at),
                "title frame rate: site outside mapped image; none patched"
            );
            return;
        }
        let target = base + site.at;
        // SAFETY: caller guarantees `base..base+size` is mapped and idle.
        let bytes = unsafe { std::slice::from_raw_parts(target as *const u8, site.len) };
        let digest = blake3::hash(bytes).to_hex();
        if digest.as_str() != site.hash {
            tracing::warn!(
                at = format_args!("{:#x}", site.at),
                "title frame rate: bytes did not match verified 1.0.2.1 site; none patched"
            );
            return;
        }
        let plen = patch_len(site.kind);
        plans.push((site.at, target, &bytes[..plen], encode_patch(site.kind, rate), plen));
    }
    for (at, target, orig, code, plen) in plans {
        // SAFETY: all 3 site digests were verified above and no title threads run yet.
        if let Err(err) = unsafe { crate::detour::patch(target, orig, &code[..plen]) } {
            tracing::warn!(
                at = format_args!("{at:#x}"),
                error = %err,
                "title frame rate: failed to patch site"
            );
            return;
        }
    }
    PATCHED.store(true, Ordering::Relaxed);
    let sim_rate = if rate == 0 { 1000 } else { rate };
    tracing::info!(
        rate,
        sim_rate,
        "title frame rate: patched cap and simulation step"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rate_handles_title_defaults_numeric_clamps_and_uncapped() {
        assert_eq!(parse_rate(""), None);
        assert_eq!(parse_rate("0"), None);
        assert_eq!(parse_rate("title"), None);
        assert_eq!(parse_rate("default"), None);
        assert_eq!(parse_rate("unlimited"), Some(0));
        assert_eq!(parse_rate("Uncapped"), Some(0));
        assert_eq!(parse_rate("120"), Some(120));
        assert_eq!(parse_rate("5000"), Some(1000));
    }

    #[test]
    fn encode_patch_writes_expected_mov_and_sim_rate_branch() {
        assert_eq!(
            &encode_patch(Kind::Load, 120)[..6],
            &[0xb8, 120, 0, 0, 0, 0x90]
        );
        assert_eq!(
            encode_patch(Kind::SimRate, 0),
            [0xb8, 0xe8, 0x03, 0, 0, 0xeb, 0x0d]
        );
        assert_eq!(
            encode_patch(Kind::SimRate, 144),
            [0xb8, 144, 0, 0, 0, 0xeb, 0x0d]
        );
    }
}
