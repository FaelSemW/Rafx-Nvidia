//! Point samples between two texels: which one they are of.
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-shader/src/emit/lower/point_round.rs`,
//! GPL-3.0-or-later).

use super::{Attr, Bin, Cast, Lower, V};
use crate::resource::Source;

#[cfg(test)]
thread_local! {
    /// A test's choice for [`on`], for its thread only.
    pub(super) static TEST_ON: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// On unless `RAFX_SHADER_POINT_ROUND=0`.
fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ON.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RAFX_SHADER_POINT_ROUND").is_none_or(|v| v != "0"))
}

/// Whether the console rounds what the sampler of these words is given: a point filter in and
/// between levels, and `TRUNC_COORD` clear.
pub(crate) fn rounds(w: &[u32; 4]) -> bool {
    let trunc = w[0] >> 27 & 1 != 0;
    let point = w[2] >> 20 & 0xF == 0;
    let between_levels = w[2] >> 26 & 3 == 2;
    !trunc && point && !between_levels
}

fn all_constant_samplers(src: &Source) -> Option<Vec<[u32; 4]>> {
    let mut words = Vec::new();
    let mut any = false;
    for leaf in src.leaves() {
        any = true;
        let Source::Constant(w) = leaf else {
            return None;
        };
        if w.len() < 4 {
            return None;
        }
        words.push([w[0], w[1], w[2], w[3]]);
    }
    any.then_some(words)
}

impl Lower<'_> {
    /// Whether the sample through sampler `src` is one whose coordinates [`Lower::round_point`]
    /// moves.
    pub(super) fn rounds_points(&self, src: &Source) -> bool {
        if !on() || self.s.pixel || self.s.mesh.is_some() || self.s.threads.is_none() {
            return false;
        }
        all_constant_samplers(src).is_some_and(|words| words.iter().all(rounds))
    }

    /// Adds 1/512 texel of level `lod` (`None`: level 0) of the texture `h` to the coordinates `cs`.
    pub(super) fn round_point(&mut self, h: V, cs: &mut [V], lod: Option<V>) {
        let c = self.cur;
        let (i32t, f32t) = (self.s.t.i32, self.s.t.f32);
        let dims = self.s.m.named_struct("dx.types.Dimensions", vec![i32t; 4]);
        let zero = self.s.m.i32(0);
        let size = self
            .s
            .op(c, "getDimensions", Attr::ReadOnly, dims, 72, &[h, zero]);
        let most = self.s.m.f32((1.0 / 512.0f32).to_bits());
        let part = match lod {
            None => most,
            Some(lod) => {
                let zero = self.s.m.f32(0);
                let lod = self.binary(35, lod, zero); // maximum
                let lod = self.unary(26, lod); // round to nearest
                let wide = self.unary(21, lod); // 2^x
                self.s.m.bin(c, Bin::Mul, wide, most)
            }
        };
        for (k, x) in cs.iter_mut().enumerate() {
            let n = self.s.m.extract(c, size, k as u32);
            let n = self.s.m.cast(c, Cast::UiToFp, n, f32t);
            let mut by = self.s.m.bin(c, Bin::SDiv, part, n);
            if lod.is_some() {
                by = self.binary(36, by, most); // minimum
            }
            *x = self.s.m.bin(c, Bin::Add, *x, by);
        }
    }
}
