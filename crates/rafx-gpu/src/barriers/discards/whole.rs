//! Pooled textures the title overwrites completely before reading (`RAFX_DISCARD_SORT`).
//!
//! Adapted from Bedrock / PengVIn (`crates/larp-gpu/src/barriers/discards/whole.rs`,
//! GPL-3.0-or-later). Kept off by default so Series S and Series X presets both
//! receive conservative zero-initialisation on every aliased discard; opt-in via
//! `RAFX_DISCARD_SORT=1` skips zero copies for full-screen targets proven to be
//! overwritten in full.

use std::sync::OnceLock;

fn sorts_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("RAFX_DISCARD_SORT")
            .ok()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    })
}

pub(super) fn sorts() -> bool {
    sorts_enabled()
}

pub(super) struct Kind {
    pub(super) format: u32,
    pub(super) size: [u32; 2],
    pub(super) rest: [u32; 3],
}

#[derive(Clone, Copy)]
enum Size {
    Is(u32, u32),
    Drawn(u32),
    DrawnUp(u32),
    Shown(u32),
}

impl Size {
    fn is(self, texture: [u32; 2], [drawn, shown]: [[u32; 2]; 2]) -> bool {
        let (whole, part, down) = match self {
            Size::Is(width, height) => return texture == [width, height],
            Size::Drawn(part) => (drawn, part, true),
            Size::DrawnUp(part) => (drawn, part, false),
            Size::Shown(part) => (shown, part, true),
        };
        texture == whole.map(|side| side.div_ceil(part))
            || (down && texture == whole.map(|side| side / part))
    }
}

type Row = (Size, [u32; 3], &'static [u32]);

const WHOLE: &[Row] = &[
    (Size::Drawn(1), [1, 1, 1], &[10, 17, 24, 28, 41, 42, 49, 61, 62, 86]),
    (Size::Drawn(1), [1, 6, 1], &[26]),
    (Size::Drawn(2), [1, 1, 1], &[34, 41, 42, 49, 54, 57]),
    (Size::Drawn(2), [1, 2, 1], &[41]),
    (Size::Drawn(2), [1, 5, 1], &[26]),
    (Size::DrawnUp(4), [1, 1, 1], &[42]),
    (Size::DrawnUp(8), [1, 1, 1], &[34, 42, 57]),
    (Size::DrawnUp(8), [13, 1, 1], &[42]),
    (Size::DrawnUp(32), [192, 1, 1], &[42]),
    (Size::Shown(2), [1, 1, 1], &[26]),
    (Size::Shown(4), [1, 8, 1], &[26]),
    (Size::Shown(8), [1, 1, 1], &[26]),
    (Size::Is(2048, 2048), [1, 1, 1], &[42, 49]),
    (Size::Is(1024, 4096), [1, 3, 1], &[56]),
    (Size::Is(512, 2048), [1, 3, 1], &[56]),
    (Size::Is(1024, 1024), [1, 6, 1], &[49]),
    (Size::Is(1024, 1024), [1, 10, 1], &[51]),
    (Size::Is(512, 512), [1, 1, 1], &[2, 16, 41]),
    (Size::Is(512, 512), [1, 9, 1], &[51]),
    (Size::Is(384, 384), [1, 1, 1], &[10]),
    (Size::Is(256, 256), [1, 1, 1], &[2, 10, 28, 34, 54, 61]),
    (Size::Is(256, 256), [1, 8, 1], &[13, 51]),
    (Size::Is(256, 1024), [1, 8, 1], &[35]),
    (Size::Is(128, 512), [1, 8, 1], &[35]),
    (Size::Is(128, 128), [1, 1, 6], &[24, 42]),
    (Size::Is(33, 33), [33, 1, 1], &[10]),
];

const AT_1080P: &[Row] = &[
    (Size::Is(480, 272), [1, 1, 1], &[41, 54]),
    (Size::Is(240, 136), [1, 1, 1], &[10, 16, 24, 41, 54]),
    (Size::Is(30, 17), [512, 1, 1], &[54, 56]),
];

const IN_PART: &[Row] = &[
    (Size::Drawn(1), [1, 1, 1], &[26]),
    (Size::Drawn(2), [1, 1, 1], &[26]),
    (Size::Drawn(2), [1, 4, 1], &[10]),
    (Size::Shown(4), [1, 1, 1], &[26]),
    (Size::Is(1136, 640), [1, 4, 1], &[10]),
];

/// Returns `[drawn, shown]` sizes when both are known.
pub(super) fn sizes() -> Option<[[u32; 2]; 2]> {
    let (width, height) = crate::host::swapchain_size()?;
    let drawn = if crate::dlss::answers() {
        crate::dlss::raw_render()?
    } else {
        [width * 2 / 3, height * 2 / 3]
    };
    Some([drawn, [width, height]])
}

pub(super) fn written_whole(kind: &Kind, sizes: [[u32; 2]; 2]) -> bool {
    let named = |rows: &[Row]| {
        rows.iter().any(|(size, rest, formats)| {
            *rest == kind.rest && formats.contains(&kind.format) && size.is(kind.size, sizes)
        })
    };
    !named(IN_PART) && (named(WHOLE) || (sizes == [[1280, 720], [1920, 1080]] && named(AT_1080P)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: [[u32; 2]; 2] = [[1280, 720], [1920, 1080]];
    const ULTRA_HD: [[u32; 2]; 2] = [[2258, 1270], [3840, 2160]];
    const PLAIN: [u32; 3] = [1, 1, 1];

    fn whole(format: u32, size: [u32; 2], rest: [u32; 3], sizes: [[u32; 2]; 2]) -> bool {
        written_whole(&Kind { format, size, rest }, sizes)
    }

    #[test]
    fn texture_written_whole_matches_format_and_dimensions() {
        assert!(whole(10, [1280, 720], PLAIN, FULL_HD));
        assert!(whole(10, [2258, 1270], PLAIN, ULTRA_HD));
        assert!(whole(41, [640, 360], [1, 2, 1], FULL_HD));
        assert!(whole(2, [256, 256], PLAIN, FULL_HD) && whole(2, [256, 256], PLAIN, ULTRA_HD));
        assert!(whole(42, [40, 23], [192, 1, 1], FULL_HD));
        assert!(whole(42, [283, 159], [13, 1, 1], ULTRA_HD));
        assert!(!whole(42, [282, 158], [13, 1, 1], ULTRA_HD));
        assert!(!whole(29, [1280, 720], PLAIN, FULL_HD));
        assert!(!whole(10, [1280, 720], PLAIN, ULTRA_HD));
        assert!(!whole(41, [640, 360], [1, 3, 1], FULL_HD));
        assert!(!whole(10, [33, 33], PLAIN, FULL_HD));
    }

    #[test]
    fn partial_textures_never_skip_zeros() {
        assert!(!whole(26, [1280, 720], PLAIN, FULL_HD));
        assert!(!whole(26, [2258, 1270], PLAIN, ULTRA_HD));
        assert!(!whole(26, [640, 360], PLAIN, FULL_HD));
        assert!(!whole(10, [640, 360], [1, 4, 1], FULL_HD));
        assert!(!whole(26, [480, 270], PLAIN, FULL_HD));
        assert!(whole(26, [960, 540], PLAIN, FULL_HD));
        assert!(!whole(26, [960, 540], PLAIN, [[1920, 1080]; 2]));
    }

    #[test]
    fn size_specific_entries_match_only_1080p() {
        for (format, size, rest) in [
            (41, [480, 272], PLAIN),
            (10, [240, 136], PLAIN),
            (56, [30, 17], [512, 1, 1]),
        ] {
            assert!(whole(format, size, rest, FULL_HD), "{format}");
            assert!(!whole(format, size, rest, ULTRA_HD), "{format}");
        }
    }
}
