//! More places to measure a vehicle from than there is room for (`RAFX_GUARD_DISTANCES`).
//!
//! After PengVIn v0.3.2 (`d3d6687`, joshdude, GPL-3.0-or-later) via Bedrock.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use rafx_loader::DetourError;

const COUNT: usize = 0x3D4_3E00;
const COUNT_IS: [u8; 7] = [0x44, 0x8B, 0xA6, 0xCC, 0x04, 0x00, 0x00];
const CAMERAS: usize = 0xAB5_6FA4;

const ROOM: u32 = 256;
const FEW: u8 = 35;

const RELIES_ON: [(usize, &[u8]); 9] = [
    (0x3D4_3C34, &[0xC5, 0xF8, 0x29, 0xB4, 0x24, 0xC0, 0x05, 0x00, 0x00]),
    (
        0x3D4_3CE7,
        &[0x48, 0xC7, 0x84, 0x24, 0xB8, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00],
    ),
    (0x3D4_3E07, &[0x4D, 0x85, 0xE4, 0x0F, 0x84, 0xAB, 0x00, 0x00, 0x00]),
    (0x3D4_3E15, &[0x4C, 0x8B, 0xAE, 0xD0, 0x04, 0x00, 0x00]),
    (0x3D4_3E24, &[0x49, 0xC1, 0xE4, 0x05]),
    (0x3D4_4369, &[0x44, 0x8B, 0x86, 0xCC, 0x04, 0x00, 0x00]),
    (0x3D4_4BD4, &[0xC7, 0x86, 0xCC, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
    (
        0x51E_CE45,
        &[
            0x41, 0x8B, 0x4E, 0x04, 0x8D, 0x41, 0x01, 0x41, 0x89, 0x46, 0x04, 0xC4, 0xC1, 0x7A,
            0x11, 0x44, 0x8E, 0x08,
        ],
    ),
    (0x51E_CE57, &[0x83, 0x3D, 0x46, 0xA1, 0x96, 0x05, 0x00]),
];

static BASE: AtomicUsize = AtomicUsize::new(0);
static CUT: AtomicU64 = AtomicU64::new(0);

fn fits(cameras: u32) -> u32 {
    (ROOM / cameras.max(1).saturating_add(1)).saturating_sub(1)
}

unsafe extern "system" fn cut(vehicle: usize) {
    let count = (vehicle + 0x4CC) as *mut u32;
    // SAFETY: the part the title's function is at, whose list it reads right behind this.
    unsafe {
        let there = count.read();
        let fit = fits(((BASE.load(Ordering::Relaxed) + CAMERAS) as *const u32).read());
        if there <= fit {
            return;
        }
        let points = ((vehicle + 0x4D0) as *const *mut [u64; 4]).read();
        points.copy_from(points.add((there - fit) as usize), fit as usize);
        count.write(fit);
        if let Some(times) = super::worth_a_line(&CUT) {
            tracing::warn!(
                times,
                points = there,
                kept = fit,
                "title guard distances: a vehicle had more points than fit, the newest stay"
            );
        }
    }
}

fn few(cut: usize) -> Vec<u8> {
    let mut stub = COUNT_IS.to_vec();
    stub.extend([0x41, 0x83, 0xFC, FEW, 0x77, 0x01, 0xC3]);
    stub.extend([0x48, 0x89, 0xF1]);
    stub.extend(super::call(cut));
    stub.extend(COUNT_IS);
    stub.push(0xC3);
    stub
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: compared first.
    unsafe {
        super::compare(base, &RELIES_ON)?;
        BASE.store(base, Ordering::Relaxed);
        rafx_loader::call_stub(base + COUNT, &COUNT_IS, &few(cut as *const () as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_points_as_fit() {
        for cameras in 0..=6u32 {
            let each = 1 + cameras.max(1);
            assert!(
                (1 + fits(cameras)) * each <= ROOM && (2 + fits(cameras)) * each > ROOM,
                "{cameras}"
            );
            assert!(fits(cameras) >= u32::from(FEW));
        }
        assert_eq!(
            [0, 1, 2, 6, 255, u32::MAX].map(fits),
            [127, 127, 84, 35, 0, 0]
        );
    }

    #[test]
    fn the_comparison_names_the_count_of_cameras() {
        let (at, bytes) = RELIES_ON[8];
        let displacement = i32::from_le_bytes(bytes[2..6].try_into().unwrap());
        assert_eq!((at + 7).wrapping_add_signed(displacement as isize), CAMERAS);
    }

    #[cfg(windows)]
    mod placed {
        use super::super::super::testing::Image;
        use super::*;

        fn title() -> Image {
            let image = Image::new();
            for (at, bytes) in RELIES_ON {
                image.write(at, bytes);
            }
            image.write(
                0x3D4_3DF6,
                &[0x56, 0x41, 0x54, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE],
            );
            image.write(COUNT, &COUNT_IS);
            image.write(0x3D4_3E10, &[0xE9, 0xA6, 0x00, 0x00, 0x00]);
            image.write(
                0x3D4_3EBB,
                &[0x44, 0x89, 0xE0, 0x48, 0x83, 0xC4, 0x28, 0x41, 0x5C, 0x5E, 0xC3],
            );
            image
        }

        #[test]
        fn a_list_that_does_not_fit_keeps_its_newest_points() {
            let image = title();
            // SAFETY: code of this test, in memory of its own.
            unsafe { place(image.base()) }.unwrap();
            for cameras in [0u32, 1, 2, 6] {
                image.write(CAMERAS, &cameras.to_le_bytes());
                let fit = fits(cameras);
                for there in [0, 1, 35, 36, fit, fit + 1, 2 * fit + 1, 5000] {
                    let mut points: Vec<[u64; 4]> =
                        (0..u64::from(there)).map(|n| [n, !n, n << 32, 7]).collect();
                    let mut part = [0u64; 0x4F0 / 8];
                    part[0x4C8 / 8] = u64::from(there) << 32 | 0x1234;
                    part[0x4D0 / 8] = points.as_mut_ptr() as u64;
                    // SAFETY: as above.
                    let count = unsafe {
                        let read: unsafe extern "system" fn(*mut u64) -> u32 =
                            std::mem::transmute(image.base() + 0x3D4_3DF6);
                        read(part.as_mut_ptr())
                    };
                    let kept = there.min(fit);
                    assert_eq!(
                        (count, part[0x4C8 / 8]),
                        (kept, u64::from(kept) << 32 | 0x1234),
                        "{cameras} {there}"
                    );
                    assert!(
                        points[..kept as usize]
                            .iter()
                            .map(|p| p[0])
                            .eq(u64::from(there - kept)..u64::from(there)),
                        "{cameras} {there}"
                    );
                }
            }
        }

        #[test]
        fn other_bytes_at_any_place_change_nothing() {
            for at in RELIES_ON.iter().map(|&(at, _)| at).chain([COUNT]) {
                let image = title();
                image.write(at, &[0x90]);
                let before = image.read(COUNT, 0x20);
                // SAFETY: as above.
                assert!(matches!(
                    unsafe { place(image.base()) },
                    Err(DetourError::OtherCode(there)) if there == image.base() + at
                ));
                assert_eq!(image.read(COUNT, 0x20), before);
            }
        }
    }
}
