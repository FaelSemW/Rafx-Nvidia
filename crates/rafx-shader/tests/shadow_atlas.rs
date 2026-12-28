//! Issue #2806: the shadow-mask atlas of the constant-cost local shadows is
//! written and read as `round(63 sqrt(v)) << 2 | min(class, 3)` by every
//! program of it, so that the tiled lighting's byte / 255 reads the
//! visibility. The translated writers' rules store the value above the class,
//! and no replacement of the atlas keeps the console's `class << 6 | value`.
//!
//! Here, not in `src/`: `emit/by_hash.rs` is among `rafx_shader::sources`, and
//! a test added to it would change the key of every kept translation. The rules
//! are read from the text of `emit/by_hash/code.rs`, whose table is the
//! crate's own.

use std::path::Path;

#[test]
fn native_writers_keep_console_shadow_mask_layout() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/emit/by_hash/code.rs");
    let text = std::fs::read_to_string(path).unwrap();
    // Native RT shadow readers use the console's class << 6 | value layout, so neither
    // ScreenSpaceOnly writer may rewrite the bits to value << 2 | class.
    assert!(!text.contains("0x342a_9848_c7dc_1377"));
    assert!(!text.contains("0x40c3_10aa_bce1_82f4"));
}

#[test]
fn replacements_keep_the_visibility_in_the_high_bits() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    for hash in [
        "96ccb14ef981fd85",
        "0e64f14fae060d04",
        "002e93a6cc2aa355",
        "07c93bfb77fecebb",
        "dbdbf36298727135",
        "b1eb5db361c10621",
        "c07823591d4c66c0",
    ] {
        let text = std::fs::read_to_string(dir.join(format!("{hash}.compute.hlsl"))).unwrap();
        let code: Vec<&str> = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect();
        let stores = code.iter().filter(|l| l.contains("mad(63.0f")).count();
        let ours = code
            .iter()
            .filter(|l| l.contains("mad(63.0f") && l.contains("<< 2u) |"))
            .count();
        assert!(
            stores > 0 && stores == ours,
            "{hash}: {ours} of {stores} stores ours"
        );
        let class_at_6 = code.iter().any(|l| l.contains(">> 6u) & 3u"));
        assert!(!class_at_6, "{hash} reads the class at bit 6");
    }
}
