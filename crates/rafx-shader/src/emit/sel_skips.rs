//! Selective skips (`RAFX_WAVE_SELECTIVE_SKIPS`, on by default; `=0` off): a console
//! wave64 compute program on a host of 32-lane waves whose cross-lane code sits where not every
//! lane runs leaves out ONLY the skips (`s_cbranch_execz`) around that cross-lane code rather than
//! every skip (`ir::without_skips(..., true)`).
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-shader/src/emit/sel_skips.rs`,
//! GPL-3.0-or-later).

use super::{Container, HostShader, emit_program, lower};
use crate::native::NativeProgram;
use crate::{ShaderError, io, ir, resource, structure};

#[cfg(test)]
thread_local! {
    pub(super) static TEST_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the selective form is tried (`RAFX_WAVE_SELECTIVE_SKIPS`, default on).
pub(super) fn on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ON.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RAFX_WAVE_SELECTIVE_SKIPS").is_none_or(|v| v != "0"))
}

/// The skips to leave out of `p` for blocks `needs`: of `regions` (`ir::skip_regions`),
/// those not yet in `out` whose regions hold one of them.
pub(super) fn around(regions: &[(usize, Vec<bool>)], out: &[usize], needs: &[usize]) -> Vec<usize> {
    regions
        .iter()
        .filter(|(b, inside)| {
            !out.contains(b)
                && needs
                    .iter()
                    .any(|&x| inside.get(x).copied().unwrap_or(false))
        })
        .map(|(b, _)| *b)
        .collect()
}

/// `p` translated with only the skips around its cross-lane code left out, and those skips.
/// `None` if it does not come to a translation for host waves (the deep form is next), or if it
/// sends lanes into more loops they may never leave than `p` has (`traps`,
/// `structure::Structured::traps`).
pub(super) fn emit(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
    traps: usize,
) -> Option<(HostShader, Option<u32>, Vec<usize>)> {
    let (r, out) = select(p, |q| {
        let st = structure::structure_stripped(q).ok()?;
        if st.traps() > traps {
            return None;
        }
        let io = io::raise(q, native).ok()?;
        let res = resource::track(q, &native.layout, native.stage, Some(&st)).ok()?;
        Some(emit_program(c, native, q, &st, &io, &res))
    })?;
    Some((r.0, r.1, out))
}

/// The loop of [`emit`], with `attempt` the translation of one form (`None`: no translation
/// of it at all). Gives the translation and the skips left out.
pub(super) fn select<T>(
    p: &ir::Program,
    mut attempt: impl FnMut(&ir::Program) -> Option<Result<(T, Option<u32>), ShaderError>>,
) -> Option<((T, Option<u32>), Vec<usize>)> {
    let regions = ir::skip_regions(p, true);
    if regions.is_empty() {
        return None;
    }
    let mut out: Vec<usize> = Vec::new();
    for _ in 1..=regions.len() + 1 {
        let q = if out.is_empty() {
            p.clone()
        } else {
            ir::without_skips_at(p, &out)?
        };
        lower::take_needs();
        let r = attempt(&q);
        let needs = lower::take_needs();
        match r? {
            Ok((shader, wave)) if wave != Some(64) => {
                return Some(((shader, wave), out));
            }
            Ok(_) => {}
            Err(ShaderError::Unsupported { what, .. })
                if lower::needs_every_lane(what) || what == lower::LANE_MASK => {}
            Err(_) => {
                return None;
            }
        }
        let more = around(&regions, &out, &needs);
        if more.is_empty() {
            return None;
        }
        out.extend(more);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selective_skips_around_finds_containing_regions_only() {
        let regions = vec![
            (1, vec![false, false, true, true, false]),
            (5, vec![false, false, false, false, false, false, true]),
        ];
        assert_eq!(around(&regions, &[], &[3]), vec![1]);
        assert_eq!(around(&regions, &[1], &[3]), Vec::<usize>::new());
        assert_eq!(around(&regions, &[], &[6]), vec![5]);
    }

    #[test]
    fn selective_skips_switch_respects_test_override() {
        TEST_ON.set(Some(false));
        assert!(!on());
        TEST_ON.set(Some(true));
        assert!(on());
        TEST_ON.set(None);
    }
}
