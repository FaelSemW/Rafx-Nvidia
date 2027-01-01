//! What scripts leave behind when a session ends (`RAFX_GUARD_SCRIPTS`).
//!
//! After PengVIn v0.3.2 (`d3d6687`, joshdude, GPL-3.0-or-later) via Bedrock.

use std::sync::atomic::{AtomicUsize, Ordering};

use rafx_loader::DetourError;

const COLLECT: usize = 0x404_6C20;
const CALL: usize = 0x29D_FB69;
const CALL_IS: [u8; 5] = [0xE8, 0xB2, 0x70, 0x66, 0x01];

const RELIES_ON: [(usize, &[u8]); 5] = [
    (
        COLLECT,
        &[
            0x48, 0x83, 0xEC, 0x28, 0xB9, 0x01, 0x00, 0x00, 0x00, 0x31, 0xD2, 0xE8, 0xC0, 0xEB,
            0x9B, 0xFC, 0xE8, 0xBB, 0x64, 0xC9, 0xFC, 0x90, 0x48, 0x83, 0xC4, 0x28, 0xE9, 0x71,
            0x9C, 0xD1, 0xFD,
        ],
    ),
    (0x1D6_09BB, &[0x41, 0x80, 0xE7, 0x01, 0x44, 0x89, 0xF8]),
    (
        0x29D_FF17,
        &[0xE8, 0x04, 0x6D, 0x66, 0x01, 0x84, 0xC0, 0x75, 0xF7],
    ),
    (
        0x29D_FB5A,
        &[
            0xB9, 0x08, 0x00, 0x00, 0x00, 0xE8, 0x7C, 0x94, 0x85, 0xFF, 0xE8, 0x77, 0x62, 0xFF,
            0xFF,
        ],
    ),
    (0x29D_FB6E, &[0xE8, 0xBD, 0x92, 0x42, 0x01]),
];

const MOST: u32 = 64;

static BASE: AtomicUsize = AtomicUsize::new(0);

fn until_none(mut again: impl FnMut() -> bool) -> (u32, bool) {
    for calls in 1..=MOST {
        if !again() {
            return (calls, true);
        }
    }
    (MOST, false)
}

unsafe extern "system" fn collect() -> bool {
    let at = BASE.load(Ordering::Relaxed) + COLLECT;
    // SAFETY: the title's function, on the thread and in the place it calls it from.
    let (collections, done) =
        until_none(|| unsafe { std::mem::transmute::<usize, unsafe extern "system" fn() -> bool>(at)() });
    if done {
        tracing::info!(
            collections,
            "title guard scripts: a session ends, nothing of its scripts is left to collect"
        );
    } else {
        tracing::warn!(
            collections,
            "title guard scripts: a session ends and its scripts still leave something to collect"
        );
    }
    !done
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: compared first.
    unsafe {
        super::compare(base, &RELIES_ON)?;
        BASE.store(base, Ordering::Relaxed);
        rafx_loader::call_site(base + CALL, &CALL_IS, collect as *const () as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_collects_until_no_finalizer_ran() {
        for ran in [0, 1, 5] {
            let mut left = ran;
            let more = || {
                left -= 1;
                left >= 0
            };
            assert_eq!(until_none(more), (ran as u32 + 1, true));
        }
        let mut calls = 0;
        let endless = || {
            calls += 1;
            true
        };
        assert_eq!(until_none(endless), (MOST, false));
        assert_eq!(calls, MOST);
    }

    #[test]
    fn the_calls_name_the_function() {
        for (at, bytes) in [(CALL, &CALL_IS[..]), (RELIES_ON[2].0, RELIES_ON[2].1)] {
            let displacement = i32::from_le_bytes(bytes[1..5].try_into().unwrap());
            assert_eq!((at + 5).wrapping_add_signed(displacement as isize), COLLECT);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_session_that_ends_goes_through_the_guard() {
        use super::super::testing::Image;
        let title = || {
            let image = Image::new();
            for (at, bytes) in RELIES_ON {
                image.write(at, bytes);
            }
            image.write(CALL, &CALL_IS);
            image
        };
        let image = title();
        // SAFETY: memory of this test.
        unsafe { place(image.base()) }.unwrap();
        let now = image.read(CALL, 5);
        assert!(now[0] == 0xE8 && now != CALL_IS);
        for at in RELIES_ON.iter().map(|&(at, _)| at).chain([CALL]) {
            let image = title();
            image.write(at, &[0x90]);
            let before = image.read(CALL, 5);
            // SAFETY: as above.
            assert!(matches!(
                unsafe { place(image.base()) },
                Err(DetourError::OtherCode(there)) if there == image.base() + at
            ));
            assert_eq!(image.read(CALL, 5), before);
        }
    }
}
