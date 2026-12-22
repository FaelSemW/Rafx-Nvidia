//! Live frame-generation status note inside F10 Inspector card.

pub(super) fn note(key: &str) -> Option<String> {
    if !matches!(key, "frame_generation" | "frame_generator") {
        return None;
    }
    let st = rafx_gpu::dlssfg::status();
    if st.is_empty() {
        return None;
    }
    Some(st)
}
