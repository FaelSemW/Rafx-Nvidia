//! Depth bias scaling for the title's 16-bit depth with stencil (`D16_S8`).
//!
//! Adapted from Bedrock / larp-more-better v0.8.1 (GPL-3.0-or-later,
//! `crates/larp-gpu/src/pipeline/d16_bias.rs`).
//!
//! Console format `118` (`D16_S8`) has no PC equivalent, so `crate::resource::pc_format`
//! maps it to 24-bit depth with stencil (`DXGI_FORMAT_D24_UNORM_S8_UINT` / `45`).
//! D3D12 counts constant `DepthBias` in ULPs of the depth buffer (`1 / 65_535` on 16-bit
//! vs `1 / 16_777_215` on 24-bit), so leaving `DepthBias` unscaled makes it 256x too
//! small and causes self-shadowing stripes on geometry. `SlopeScaledDepthBias` and
//! `DepthBiasClamp` are depth-domain values and stay unchanged.
//!
//! Controlled by `RAFX_D16_BIAS` (on by default; set `0` or `off` to disable).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use super::GraphicsState;

/// The console's 16-bit depth + stencil format (`D16_S8`).
const D16_S8: u32 = 118;

/// Tracks the title's raw constant bias alongside whether its depth format is [`D16_S8`],
/// independent of subobject arrival order in a pipeline state stream.
#[derive(Clone, Copy, Default)]
pub(super) struct TitleBias {
    steps: i32,
    d16: bool,
}

impl TitleBias {
    /// Returns the host-scaled constant `DepthBias` (`1` step of 16-bit depth equals
    /// `256` steps of 24-bit depth within `0.002%`).
    pub(super) fn host(self, enabled: bool) -> i32 {
        if self.d16 && enabled {
            self.steps.saturating_mul(256)
        } else {
            self.steps
        }
    }
}

fn env_enabled(value: Option<&str>) -> bool {
    !value.is_some_and(|v| {
        let trimmed = v.trim();
        trimmed == "0" || trimmed.eq_ignore_ascii_case("off")
    })
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| env_enabled(std::env::var("RAFX_D16_BIAS").ok().as_deref()))
}

impl GraphicsState {
    /// Updates cached constant bias after reading subobject `10` (`RasterizerState`).
    pub(super) fn bias_read(&mut self) {
        self.depth_bias.steps = self.rasterizer.DepthBias;
        self.scale_bias();
    }

    /// Updates depth-format status after reading subobject `16` (`DSVFormat`).
    pub(super) fn depth_format_read(&mut self, format: u32) {
        self.depth_bias.d16 = format == D16_S8;
        self.scale_bias();
    }

    fn scale_bias(&mut self) {
        static SAID: AtomicBool = AtomicBool::new(false);
        self.rasterizer.DepthBias = self.depth_bias.host(enabled());
        if self.depth_bias.d16 && self.depth_bias.steps != 0 && !SAID.swap(true, Relaxed) {
            tracing::info!(
                title = self.depth_bias.steps,
                host = self.rasterizer.DepthBias,
                "depth bias: scaling 16-bit depth-stencil DepthBias x256 for 24-bit host format (RAFX_D16_BIAS=0 to disable)"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D12::D3D12_RASTERIZER_DESC;

    fn feed<T: Copy>(state: &mut GraphicsState, kind: u32, data: T) {
        #[repr(C)]
        struct Subobject<T>(u32, T);
        let subobject = Subobject(kind, data);
        assert_eq!(std::mem::offset_of!(Subobject<T>, 1), 4);
        // SAFETY: `subobject` holds a whole subobject of type `kind`.
        assert!(unsafe { state.read(kind, std::ptr::from_ref(&subobject).cast()) });
    }

    fn rasterizer(bias: i32) -> D3D12_RASTERIZER_DESC {
        D3D12_RASTERIZER_DESC {
            DepthBias: bias,
            DepthBiasClamp: 0.5,
            SlopeScaledDepthBias: 1.5,
            ..Default::default()
        }
    }

    fn state(bias: i32, format: u32) -> GraphicsState {
        let mut state = GraphicsState::default();
        feed(&mut state, 10, rasterizer(bias));
        feed(&mut state, 16, format);
        state
    }

    #[test]
    fn step_of_16_bit_depth_scales_by_256_for_24_bit_host() {
        for (title, host) in [
            (0, 0),
            (2, 512),
            (-4, -1024),
            (i32::MAX, i32::MAX),
            (i32::MIN, i32::MIN),
        ] {
            assert_eq!(TitleBias { steps: title, d16: true }.host(true), host);
            assert_eq!(TitleBias { steps: title, d16: false }.host(true), title);
            assert_eq!(TitleBias { steps: title, d16: true }.host(false), title);
        }
        let (title, host) = (1.0 / 65_535.0, 256.0 / 16_777_215.0);
        assert!(f64::abs(host / title - 1.0) < 2e-5);
    }

    #[test]
    fn title_format_scales_in_either_subobject_order_and_never_doubles() {
        for format_first in [false, true] {
            let mut s = GraphicsState::default();
            if format_first {
                feed(&mut s, 16, D16_S8);
            }
            feed(&mut s, 10, rasterizer(-4));
            if !format_first {
                feed(&mut s, 16, D16_S8);
            }
            assert_eq!(s.depth_format.0, 45);
            assert_eq!(s.rasterizer.DepthBias, if enabled() { -1024 } else { -4 });
            assert_eq!(s.rasterizer.DepthBiasClamp, 0.5);
            assert_eq!(s.rasterizer.SlopeScaledDepthBias, 1.5);

            for format in [45, 20, 40, 55] {
                feed(&mut s, 16, format);
                assert_eq!(s.depth_format.0 as u32, format);
                assert_eq!(s.rasterizer.DepthBias, -4, "format {format}");
            }

            feed(&mut s, 16, D16_S8);
            feed(&mut s, 16, D16_S8);
            assert_eq!(s.rasterizer.DepthBias, if enabled() { -1024 } else { -4 });
        }
    }

    #[test]
    fn only_affected_pipeline_changes_key_and_blob_name() {
        let key = |s: &GraphicsState| {
            crate::pipeline::make::key_of([("pixel", "00")].into_iter(), Some(s))
        };
        let name = |s: &GraphicsState| {
            crate::pipeline::blobs::name("graphics", b"root", &[b"vs+ps"], s.describe())
        };
        let before = |bias: i32| state(bias, 45);
        for (bias, format) in [(0, D16_S8), (-4, 45)] {
            assert_eq!(key(&state(bias, format)), key(&before(bias)));
            assert_eq!(name(&state(bias, format)), name(&before(bias)));
        }
        if enabled() {
            assert_ne!(key(&state(-4, D16_S8)), key(&before(-4)));
            assert_ne!(name(&state(-4, D16_S8)), name(&before(-4)));
        }
    }

    #[test]
    fn zero_and_off_disable_d16_bias() {
        for value in ["0", " 0 ", "off", " OFF", "Off"] {
            assert!(!env_enabled(Some(value)), "{value:?}");
        }
        for value in [None, Some(""), Some("1"), Some("on"), Some("yes")] {
            assert!(env_enabled(value), "{value:?}");
        }
    }
}
