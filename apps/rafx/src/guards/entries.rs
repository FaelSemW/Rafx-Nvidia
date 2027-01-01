//! An ambient entry marked as taken before it is made (`RAFX_GUARD_ENTRIES`).
//!
//! After PengVIn v0.3.2 (`d3d6687`, joshdude, GPL-3.0-or-later) via Bedrock.

use rafx_loader::DetourError;

const MARK: usize = 0xE5_0F92;
const MARK_IS: [u8; 11] = [0x8B, 0x41, 0x30, 0x4C, 0x8B, 0x41, 0x28, 0x43, 0x09, 0x04, 0x88];
const NOTHING: [u8; 11] = [
    0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0x1F, 0x00,
];
const LAST: usize = 0xE5_1040;
const LAST_IS: [u8; 5] = [0xE8, 0xBB, 0x2E, 0x05, 0x04];
const STORE: usize = 0x4EA_3F00;
const POOL: usize = 0xA04_EC10;

const RELIES_ON: [(usize, &[u8]); 7] = [
    (0xE5_0F49, &[0x48, 0x8B, 0x0D, 0xC0, 0xDC, 0x1F, 0x09]),
    (
        0xE5_0F86,
        &[0xF0, 0x4C, 0x0F, 0xB1, 0x59, 0x20, 0x75, 0xD0, 0xF0, 0xFF, 0x41, 0x10],
    ),
    (MARK, &MARK_IS),
    (
        0xE5_0F9D,
        &[
            0x48, 0x8B, 0x39, 0x48, 0x85, 0xFF, 0x0F, 0x84, 0xA6, 0x00, 0x00, 0x00, 0x8B, 0x41,
            0x08, 0x0F, 0xAF, 0xC2, 0x48, 0x01, 0xC7, 0x48, 0x83, 0x79, 0x18, 0x00, 0x74, 0x08,
            0x48, 0x89, 0xFA, 0xE8, 0x6F, 0xB0, 0x1F, 0xFF, 0x48, 0x89, 0xF9, 0xE8, 0x87, 0x00,
            0x00, 0x00,
        ],
    ),
    (0xE5_1011, &[0x89, 0xC2]),
    (
        0xE5_1045,
        &[0x48, 0x89, 0xF8, 0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3],
    ),
    (STORE, &[0x48, 0x89, 0x11, 0xC3]),
];

fn last(pool: usize) -> Vec<u8> {
    let mut stub = vec![0x48, 0x89, 0x11];
    stub.extend([0x48, 0xB8]);
    stub.extend((pool as u64).to_le_bytes());
    stub.extend([0x48, 0x8B, 0x00]);
    stub.extend([0x8B, 0x48, 0x30]);
    stub.extend([0x48, 0x8B, 0x40, 0x28]);
    stub.extend([0xF0, 0x09, 0x0C, 0x90]);
    stub.push(0xC3);
    stub
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: compared first.
    unsafe {
        super::compare(base, &RELIES_ON)?;
        rafx_loader::call_stub(base + LAST, &LAST_IS, &last(base + POOL))?;
        rafx_loader::patch(base + MARK, &MARK_IS, &NOTHING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_comparisons_name_the_pool_and_what_is_called() {
        let to = |end: usize, distance: &[u8]| {
            end.wrapping_add_signed(i32::from_le_bytes(distance.try_into().unwrap()) as isize)
        };
        let (at, bytes) = RELIES_ON[0];
        assert_eq!(to(at + 7, &bytes[3..]), POOL);
        assert_eq!(to(LAST + 5, &LAST_IS[1..]), STORE);
    }

    #[cfg(windows)]
    mod placed {
        use super::super::super::testing::Image;
        use super::*;

        const PLACES: u32 = 3;
        const ENTRY: usize = 0xCB0;
        const TAKEN: u32 = 0x1_FFFF;

        fn title() -> Image {
            let image = Image::new();
            for (at, bytes) in RELIES_ON {
                image.write(at, bytes);
            }
            image.write(LAST, &LAST_IS);
            image.write(
                0xE5_0F40,
                &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xCE],
            );
            image.write(
                0xE5_0F50,
                &[0x41, 0x89, 0xD1, 0x48, 0x8B, 0x41, 0x20, 0x49, 0x89, 0xC3, 0xEB, 0x2A],
            );
            image.write(
                0xE5_0FC9,
                &[0x48, 0x8D, 0x8F, 0x80, 0x0A, 0x00, 0x00, 0x44, 0x89, 0xCA, 0xEB, 0x6B],
            );
            let mut made = vec![0x48, 0xB8];
            made.extend(((image.base() + POOL) as u64).to_le_bytes());
            made.extend([0x48, 0x8B, 0x00, 0x48, 0x8B, 0x40, 0x28]);
            made.extend([0x42, 0x8B, 0x04, 0x88, 0x89, 0x01, 0xC3]);
            image.write(0xE5_1050, &made);
            image
        }

        fn free(n: u32) -> u32 {
            5 << 17 | (n + 1)
        }

        fn make_all(image: &Image) -> Vec<(u32, Vec<u32>)> {
            let mut entries = vec![0u64; PLACES as usize * ENTRY / 8];
            let mut marks: Vec<u32> = (0..PLACES).map(free).collect();
            let mut pool = [
                entries.as_mut_ptr() as u64,
                u64::from(PLACES) << 32 | ENTRY as u64,
                0,
                0,
                0,
                marks.as_mut_ptr() as u64,
                u64::from(TAKEN),
            ];
            image.write(POOL, &(pool.as_mut_ptr() as u64).to_le_bytes());
            let mut all = Vec::new();
            for n in 0..PLACES {
                // SAFETY: the code above.
                let (entry, seen, number) = unsafe {
                    let make: unsafe extern "system" fn(usize, u32) -> *const u64 =
                        std::mem::transmute(image.base() + 0xE5_0F40);
                    let entry = make(0, n);
                    (
                        entry as usize,
                        entry.cast::<u32>().read(),
                        entry.add(0xA80 / 8).read(),
                    )
                };
                assert_eq!(
                    (entry, number),
                    (entries.as_ptr() as usize + n as usize * ENTRY, u64::from(n))
                );
                all.push((seen, marks.clone()));
            }
            assert_eq!(pool[2], u64::from(PLACES));
            all
        }

        #[test]
        fn a_place_is_marked_once_its_entry_is_made() {
            let image = title();
            let taken = |n: u32| free(n) | TAKEN;
            let after = [
                [taken(0), free(1), free(2)],
                [taken(0), taken(1), free(2)],
                [taken(0), taken(1), taken(2)],
            ];
            for (n, (seen, marks)) in (0..PLACES).zip(make_all(&image)) {
                assert_eq!(
                    (seen, marks.as_slice()),
                    (taken(n), after[n as usize].as_slice()),
                    "the title's own order, {n}"
                );
            }
            // SAFETY: code of this test, in memory of its own.
            unsafe { place(image.base()) }.unwrap();
            for (n, (seen, marks)) in (0..PLACES).zip(make_all(&image)) {
                assert_eq!(
                    (seen, marks.as_slice()),
                    (free(n), after[n as usize].as_slice()),
                    "{n}"
                );
            }
        }

        #[test]
        fn other_bytes_at_any_place_change_nothing() {
            for at in RELIES_ON.iter().map(|&(at, _)| at).chain([LAST]) {
                let image = title();
                image.write(at, &[0x90]);
                let before = image.read(0xE5_0F40, 0x130);
                // SAFETY: as above.
                assert!(matches!(
                    unsafe { place(image.base()) },
                    Err(DetourError::OtherCode(there)) if there == image.base() + at
                ));
                assert_eq!(image.read(0xE5_0F40, 0x130), before);
            }
        }
    }
}
