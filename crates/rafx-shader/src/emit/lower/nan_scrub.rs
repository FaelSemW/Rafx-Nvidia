//! Opt-in NaN/Inf scrubbing (`RAFX_SHADER_NAN_SCRUB=1`, off by default): a NaN or an infinity
//! a pixel program writes as a float colour, or a program stores to a float image, is written as 0.
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-shader/src/emit/lower/nan_scrub.rs`,
//! GPL-3.0-or-later).

use super::{Bin, Lower, V, pred};

#[cfg(test)]
thread_local! {
    /// A test's choice for [`on`], for its thread only.
    pub(super) static TEST_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether `RAFX_SHADER_NAN_SCRUB=1`.
pub(crate) fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ON.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("RAFX_SHADER_NAN_SCRUB").is_ok_and(|v| v.trim() == "1"))
}

impl Lower<'_> {
    /// `f` (an f32), or 0 where it is a NaN or an infinity, with the switch on; `f` itself
    /// (nothing emitted) with it off.
    pub(super) fn scrub_nan(&mut self, f: V) -> V {
        if !on() {
            return f;
        }
        self.scrub_nan_value(f)
    }

    /// `f`, or 0 where its exponent bits are all set (NaN or infinity).
    pub(super) fn scrub_nan_value(&mut self, f: V) -> V {
        let c = self.cur;
        let bits = self.as_int(f);
        let mask = self.s.m.i32(0x7FFF_FFFF);
        let abs = self.s.m.bin(c, Bin::And, bits, mask);
        let inf = self.s.m.i32(0x7F80_0000);
        let bad = self.s.m.cmp(c, pred::IUGE, abs, inf);
        let zero = self.s.m.f32(0);
        self.s.m.select(c, bad, zero, f)
    }
}
