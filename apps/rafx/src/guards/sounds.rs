//! A sound with an effect that is not whole (`RAFX_GUARD_SOUNDS`).
//!
//! Adapted from Bedrock (`apps/larp/src/guards/sounds.rs`, GPL-3.0-or-later).

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use rafx_loader::DetourError;

const CALL: usize = 0x6D_906D;
const CALL_IS: [u8; 5] = [0xE8, 0x0E, 0x06, 0x78, 0x04];
const SOUND: usize = 0x4E5_9680;

const OBJECTS: usize = 0x508;
const COUNT: usize = 36;
const OUTPUT: usize = 0x801;
const SILENT: usize = 0x80A;

const RELIES_ON: [(usize, &[u8]); 5] = [
    (0x6D_9067, &[0x48, 0x01, 0xCB, 0x48, 0x89, 0xD9]),
    (CALL, &CALL_IS),
    (0x6D_9072, &[0xC5, 0xCA, 0x58, 0xB3, 0xC0, 0x07, 0x00, 0x00]),
    (
        0x4E5_96CF,
        &[
            0x66, 0xC7, 0x86, 0x01, 0x08, 0x00, 0x00, 0x00, 0x01, 0xC6, 0x86, 0x0A, 0x08, 0x00,
            0x00, 0x01, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3,
        ],
    ),
    (
        0x4E5_9830,
        &[
            0x48, 0x8B, 0x8C, 0xFE, 0x08, 0x05, 0x00, 0x00, 0x48, 0x85, 0xC9, 0x75, 0x0B, 0x48,
            0xFF, 0xC7, 0x48, 0x83, 0xFF, 0x24, 0x75, 0xEA, 0xEB, 0x1E, 0x48, 0x8B, 0x01, 0x48,
            0x8B, 0x40, 0x40,
        ],
    ),
];

static TITLES: AtomicUsize = AtomicUsize::new(0);
static PASSED_OVER: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn sound(sound: *mut u8) {
    // SAFETY: inside the sound, by contract.
    let whole = |i: usize| unsafe {
        let object = sound
            .add(OBJECTS + 8 * i)
            .cast::<*const usize>()
            .read_volatile();
        object.is_null() || object.read_volatile() != 0
    };
    if (0..COUNT).all(whole) {
        // SAFETY: the title's own function, stored before the call came here.
        unsafe {
            let title: unsafe extern "system" fn(*mut u8) =
                std::mem::transmute(TITLES.load(Ordering::Acquire));
            title(sound);
        }
        return;
    }
    // SAFETY: what the title writes itself in a sound that is over.
    unsafe {
        sound.add(OUTPUT).cast::<u16>().write_unaligned(0x100);
        sound.add(SILENT).write(1);
    }
    if let Some(count) = super::worth_a_line(&PASSED_OVER) {
        tracing::warn!(
            count,
            "title guard sounds: an effect of a sound is empty, the sound is silent for this mix"
        );
    }
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: compared first.
    unsafe {
        super::compare(base, &RELIES_ON)?;
        TITLES.store(base + SOUND, Ordering::Release);
        rafx_loader::call_site(base + CALL, &CALL_IS, sound as *const () as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_is_the_one_of_the_function() {
        let to = i32::from_le_bytes(CALL_IS[1..].try_into().unwrap());
        assert_eq!((CALL + 5).wrapping_add_signed(to as isize), SOUND);
    }

    #[cfg(windows)]
    mod placed {
        use super::super::super::testing::Image;
        use super::*;

        const ENTER: usize = 0x6D_9060;

        fn title() -> Image {
            let image = Image::new();
            for (at, bytes) in RELIES_ON {
                image.write(at, bytes);
            }
            image.write(ENTER, &[0x53, 0x48, 0x83, 0xEC, 0x20, 0x31, 0xDB]);
            image.write(CALL + 5 + 8, &[0x48, 0x83, 0xC4, 0x20, 0x5B, 0xC3]);
            image.write(SOUND, &[0xC6, 0x01, 0x07, 0xC3]);
            image
        }

        fn mixed(image: &Image, sound: &mut [u64; 0x104]) -> (u8, u16, u8) {
            // SAFETY: code of this test.
            unsafe {
                let mix: unsafe extern "system" fn(*mut u8) =
                    std::mem::transmute(image.base() + ENTER);
                let at = sound.as_mut_ptr().cast::<u8>();
                mix(at);
                (
                    at.read(),
                    at.add(OUTPUT).cast::<u16>().read_unaligned(),
                    at.add(SILENT).read(),
                )
            }
        }

        #[test]
        fn a_sound_with_an_empty_effect_is_silent_for_the_mix_and_no_longer() {
            let image = title();
            // SAFETY: code of this test, in memory of its own.
            unsafe { place(image.base()) }.unwrap();
            let functions = [1usize; 16];
            let mut effect = [functions.as_ptr() as usize, 0];
            let before = PASSED_OVER.load(Ordering::Relaxed);
            for place in [0, 17, COUNT - 1] {
                let mut sound = [0u64; 0x104];
                assert_eq!(mixed(&image, &mut sound), (7, 0, 0), "no effect at all");
                sound[OBJECTS / 8 + place] = effect.as_ptr() as u64;
                sound[0] = 0;
                assert_eq!(mixed(&image, &mut sound), (7, 0, 0), "a whole one");
                sound[0] = 0;
                let made = std::mem::take(&mut effect[0]);
                assert_eq!(mixed(&image, &mut sound), (0, 0x100, 1), "an empty one");
                effect[0] = made;
                assert_eq!(mixed(&image, &mut sound).0, 7, "whole again");
            }
            assert_eq!(PASSED_OVER.load(Ordering::Relaxed) - before, 3);
        }

        #[test]
        fn other_bytes_change_nothing() {
            for (at, _) in RELIES_ON {
                let image = title();
                image.write(at + 1, &[0xCC]);
                let before = image.read(ENTER, 0x20);
                // SAFETY: as above.
                assert!(matches!(
                    unsafe { place(image.base()) },
                    Err(DetourError::OtherCode(there)) if there == image.base() + at
                ));
                assert_eq!(image.read(ENTER, 0x20), before);
            }
        }
    }
}
