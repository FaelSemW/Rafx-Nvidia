//! A child entity that is gone (`RAFX_GUARD_CHILD`), from larp-more-better v0.8.1 via Bedrock.

use std::sync::atomic::AtomicU64;

use rafx_loader::DetourError;

const HAND_ON: usize = 0xDA_B0EE;
const HAND_ON_IS: [u8; 6] = [0x49, 0x8B, 0x07, 0xFF, 0x50, 0x28];
const HANDED_ON: usize = 0xDA_B11F;

const ASK: usize = 0xDA_B157;
const ASK_IS: [u8; 5] = [0xBA, 0x90, 0x82, 0x45, 0x1D];
const ASKED: usize = 0xDA_B196;

static GONE: AtomicU64 = AtomicU64::new(0);

extern "system" fn gone() {
    if let Some(count) = super::worth_a_line(&GONE) {
        tracing::warn!(
            count,
            "title guard child: a child entity is gone, the title goes on without it"
        );
    }
}

fn back_to(from: usize, to: usize) -> [u8; 6] {
    [0x48, 0x83, 0x04, 0x24, (to - (from + 5)) as u8, 0xC3]
}

fn hand_on(gone: usize) -> Vec<u8> {
    let mut stub = vec![
        0x49, 0x8B, 0x07, 0x48, 0x85, 0xC0, 0x74, 0x03, 0xFF, 0x60, 0x28,
    ];
    stub.extend(super::call(gone));
    stub.extend(back_to(HAND_ON, HANDED_ON));
    stub
}

fn ask(gone: usize) -> Vec<u8> {
    let mut stub = vec![0x48, 0x83, 0x3F, 0x00, 0x74, 0x06];
    stub.extend(ASK_IS);
    stub.push(0xC3);
    stub.extend(super::call(gone));
    stub.extend(back_to(ASK, ASKED));
    stub
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    let gone = gone as *const () as usize;
    // SAFETY: compared first.
    unsafe {
        super::compare(base, &[(HAND_ON, &HAND_ON_IS), (ASK, &ASK_IS)])?;
        rafx_loader::call_stub(base + HAND_ON, &HAND_ON_IS, &hand_on(gone))?;
        rafx_loader::call_stub(base + ASK, &ASK_IS, &ask(gone))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::testing::Image;
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    static HANDED: AtomicU64 = AtomicU64::new(0);

    extern "system" fn takes_state(_: *const usize) {
        HANDED.fetch_add(1, Relaxed);
    }

    extern "system" fn is_a(_: *const usize, kind: u32) -> bool {
        kind == 0x1D45_8290
    }

    fn title() -> Image {
        let image = Image::new();
        image.write(
            0xDA_B000,
            &[0x41, 0x57, 0x48, 0x83, 0xEC, 0x20, 0x49, 0x89, 0xCF, 0xE9],
        );
        image.write(0xDA_B00A, &((HAND_ON - 0xDA_B00E) as u32).to_le_bytes());
        image.write(HAND_ON, &HAND_ON_IS);
        image.write(0xDA_B0F4, &[0xB8, 1, 0, 0, 0, 0xEB, 0x26]);
        image.write(
            HANDED_ON,
            &[0x31, 0xC0, 0x48, 0x83, 0xC4, 0x20, 0x41, 0x5F, 0xC3],
        );
        image.write(
            0xDA_B040,
            &[0x57, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCF, 0xE9],
        );
        image.write(0xDA_B049, &((ASK - 0xDA_B04D) as u32).to_le_bytes());
        image.write(ASK, &ASK_IS);
        image.write(
            0xDA_B15C,
            &[
                0x48, 0x8B, 0x07, 0x48, 0x89, 0xF9, 0xFF, 0x90, 0x90, 0, 0, 0, 0x0F, 0xB6, 0xC0,
                0xEB, 0x2B,
            ],
        );
        image.write(ASKED, &[0xB0, 7, 0x48, 0x83, 0xC4, 0x20, 0x5F, 0xC3]);
        image
    }

    #[test]
    fn a_child_that_is_gone_is_passed_over_and_the_others_are_not() {
        let image = title();
        // SAFETY: code of this test, in memory of its own.
        unsafe { place(image.base()) }.unwrap();
        let mut vtable = [0usize; 0x13];
        vtable[0x28 / 8] = takes_state as *const () as usize;
        vtable[0x90 / 8] = is_a as *const () as usize;
        let (there, away) = ([vtable.as_ptr() as usize, 5], [0usize, 5]);
        type Run = extern "system" fn(*const usize) -> u32;
        // SAFETY: as above.
        let hand: Run = unsafe { std::mem::transmute(image.base() + 0xDA_B000) };
        // SAFETY: as above.
        let ask: Run = unsafe { std::mem::transmute(image.base() + 0xDA_B040) };
        let (handed, before) = (HANDED.load(Relaxed), GONE.load(Relaxed));
        for _ in 0..3 {
            assert_eq!((hand(there.as_ptr()), hand(away.as_ptr())), (1, 0));
            assert_eq!((ask(there.as_ptr()), ask(away.as_ptr()) & 0xFF), (1, 7));
        }
        assert_eq!(
            (HANDED.load(Relaxed) - handed, GONE.load(Relaxed) - before),
            (3, 6)
        );
    }

    #[test]
    fn other_bytes_at_either_place_change_nothing() {
        for at in [HAND_ON, ASK] {
            let image = title();
            image.write(at + 1, &[0xCC]);
            let before = image.read(0xDA_B000, 0x1B0);
            // SAFETY: as above.
            assert!(matches!(
                unsafe { place(image.base()) },
                Err(DetourError::OtherCode(there)) if there == image.base() + at
            ));
            assert_eq!(image.read(0xDA_B000, 0x1B0), before);
        }
    }
}
