//! Bounds checks for dynamic LDS (`addrspace(3)`) reads, writes, and atomics
//! (`RAFX_SHADER_LDS_BOUNDS`, on by default; `=0` off).
//!
//! Matches RDNA2 hardware semantics (`CS_SortRayTiles` / `a1bf269d5b19f025`):
//! out-of-bounds reads return `0` and out-of-bounds writes/atomics are dropped,
//! clamped strictly to the title's declared LDS size ([`Lower::title_lds_dwords`])
//! so OOB title indices cannot clobber appended translator scratch slots
//! (`exchange`, `batch_slots`, `halves`, `gone_slot`) or fault on host GPUs.
//! Statically in-bounds constant offsets emit zero extra instructions.
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-shader/src/emit/lower/lds.rs`,
//! GPL-3.0-or-later).

use super::*;

#[cfg(test)]
thread_local! {
    pub(super) static TEST_BOUNDS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether dynamic LDS accesses are bounds-checked against [`Lower::title_lds_dwords`]
/// (`RAFX_SHADER_LDS_BOUNDS`; on unless `=0`).
pub(super) fn bounds_on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_BOUNDS.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("RAFX_SHADER_LDS_BOUNDS").as_deref() != Ok("0"))
}

/// A resolved LDS dword address with optional bounds check.
pub(super) enum LdsAddr {
    /// Unchecked pointer (bounds checks disabled, or constant index statically in bounds).
    Direct(V),
    /// Dynamic pointer `p` valid only when `in_bounds` (`i1`) is true.
    Checked { p: V, in_bounds: V },
    /// Statically out of bounds: reads return `0`; writes and atomics are dropped.
    OutOfBounds,
}

impl Lower<'_> {
    /// Number of dwords belonging to the title's own LDS allocation (excluding any
    /// trailing translator scratch slots appended onto `self.s.lds_dwords`).
    pub(super) fn title_lds_dwords(&self) -> u32 {
        let mut n = self.s.lds_dwords;
        if let Some((at, ..)) = self.exchange {
            n = n.min(at);
        }
        if let Some((at, _)) = self.batch_slots {
            n = n.min(at);
        }
        if let Some(at) = self.halves {
            n = n.min(at);
        }
        if let Some(at) = self.gone_slot {
            n = n.min(at);
        }
        n
    }

    /// Resolves LDS dword pointer for byte address `a + bytes`, optionally bounds-checking
    /// against [`Self::title_lds_dwords`] (`RAFX_SHADER_LDS_BOUNDS`), and preserving
    /// `IDLE_LDS_READS` clamping for idle lanes on guarded reads.
    ///
    /// When `clamp_for_read` is true, a dynamic out-of-bounds index is clamped to `0` so the
    /// caller can issue a branchless `load` and select `0` when `!in_bounds`.
    pub(super) fn lds_addr(
        &mut self,
        a: V,
        bytes: u32,
        clamp_for_read: bool,
        idle_guard: Option<V>,
    ) -> LdsAddr {
        let c = self.cur;
        let bound = self.title_lds_dwords();
        let check = bounds_on();
        if check && bound == 0 {
            return LdsAddr::OutOfBounds;
        }
        if let Some(base) = self.s.m.int_value(a).map(|k| k as u32) {
            let idx = base.wrapping_add(bytes) >> 2;
            if check && idx >= bound {
                return LdsAddr::OutOfBounds;
            }
            let idx_v = self.s.m.i32(idx);
            let lds = self.s.lds();
            return LdsAddr::Direct(self.s.m.element(c, lds, idx_v));
        }
        let o = self.s.m.i32(bytes);
        let at = self.s.m.bin(c, Bin::Add, a, o);
        let two = self.s.m.i32(2);
        let mut index = self.s.m.bin(c, Bin::LShr, at, two);
        if let Some(g) = idle_guard {
            let z = self.s.m.i32(0);
            index = self.s.m.select(c, g, index, z);
        }
        if !check {
            let lds = self.s.lds();
            return LdsAddr::Direct(self.s.m.element(c, lds, index));
        }
        let limit = self.s.m.i32(bound);
        let in_bounds = self.s.m.cmp(c, pred::IULT, index, limit);
        let idx = if clamp_for_read {
            let z = self.s.m.i32(0);
            self.s.m.select(c, in_bounds, index, z)
        } else {
            index
        };
        let lds = self.s.lds();
        let p = self.s.m.element(c, lds, idx);
        LdsAddr::Checked { p, in_bounds }
    }

    /// Loads one dword from a resolved LDS address, returning `0` when out of bounds.
    pub(super) fn lds_load(&mut self, addr: LdsAddr) -> V {
        let c = self.cur;
        match addr {
            LdsAddr::Direct(p) => self.s.m.load(c, p),
            LdsAddr::Checked { p, in_bounds } => {
                let v = self.s.m.load(c, p);
                let z = self.s.m.i32(0);
                self.s.m.select(c, in_bounds, v, z)
            }
            LdsAddr::OutOfBounds => self.s.m.i32(0),
        }
    }

    pub(super) fn and_cond(&mut self, a: Option<V>, b: V) -> V {
        match a {
            Some(g) => self.s.m.bin(self.cur, Bin::And, g, b),
            None => b,
        }
    }
}
