//! The title's bytes at the places a hook is about to change or lean on.
//!
//! Adapted from Bedrock (`apps/larp/src/sites.rs`, GPL-3.0-or-later).

/// An address in the title's image and the bytes the hook was written for.
pub type Site = (usize, &'static [u8]);

/// Env switch defaulting to enabled (`0`, `off`, `false`, `no` disable it).
pub(crate) fn env_on(name: &str) -> bool {
    !std::env::var(name).is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no"
        )
    })
}

/// The first site whose bytes are not the expected ones: with one, a hook leaves the title alone.
///
/// # Safety
/// An image of `size` bytes is mapped at `base`.
pub unsafe fn unlike<'a>(
    base: usize,
    size: usize,
    sites: impl IntoIterator<Item = (usize, &'a [u8])>,
) -> Option<usize> {
    // SAFETY: the caller's.
    sites
        .into_iter()
        .find(|&(at, bytes)| unsafe { other(base, size, at, bytes) })
        .map(|(at, _)| at)
}

/// Whether there is anything but `bytes` at `at`, or no such place in the image.
///
/// # Safety
/// An image of `size` bytes is mapped at `base`.
pub unsafe fn other(base: usize, size: usize, at: usize, bytes: &[u8]) -> bool {
    at.checked_add(bytes.len()).is_none_or(|end| end > size)
        // SAFETY: inside the mapped image, checked just before.
        || unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) } != bytes
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn the_first_place_with_other_bytes_is_named() {
        let image = [0x90u8, 0xe8, 1, 2, 3, 4, 0xc3];
        // SAFETY: the array is the image.
        let unlike = |sites: &[super::Site]| unsafe {
            super::unlike(image.as_ptr() as usize, image.len(), sites.iter().copied())
        };
        assert_eq!(unlike(&[(0, &[0x90]), (1, &[0xe8, 1, 2, 3, 4])]), None);
        assert_eq!(unlike(&[(0, &[0x90]), (6, &[0xcc]), (1, &[0xe9])]), Some(6));
        assert_eq!(unlike(&[(6, &[0xc3, 0xcc])]), Some(6), "past the image's end");
        assert_eq!(unlike(&[(usize::MAX, &[0xc3])]), Some(usize::MAX));
    }
}
