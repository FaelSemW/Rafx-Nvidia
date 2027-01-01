//! Events and locks the title lends, counted in half of their bits (`RAFX_GUARD_EVENTS`).
//!
//! After PengVIn v0.3.2 (`d3d6687`, joshdude, GPL-3.0-or-later) via Bedrock.

use std::sync::atomic::AtomicU64;

use rafx_loader::DetourError;

const EVENT: usize = 0x55D_43A0;
const LOCK: usize = 0xAD_5DB0;
const MASK: usize = 0xC;
const MASK_IS: [u8; 13] = [
    0xBA, 0xFE, 0xFF, 0xFF, 0xFF, 0xD3, 0xC2, 0x48, 0x63, 0xD2, 0x48, 0x21, 0xC2,
];

const AROUND: [(usize, &[u8]); 4] = [
    (
        EVENT,
        &[0x48, 0x8B, 0x05, 0x59, 0x1B, 0xA1, 0x04, 0xF3, 0x48, 0x0F, 0xBC, 0xC8],
    ),
    (
        EVENT + MASK + MASK_IS.len(),
        &[
            0xF0, 0x48, 0x0F, 0xB1, 0x15, 0x3E, 0x1B, 0xA1, 0x04, 0x75, 0xE3, 0x48, 0x8D, 0x05,
            0xF5, 0x17, 0xA1, 0x04, 0x48, 0x8D, 0x04, 0xC8, 0xC3,
        ],
    ),
    (
        LOCK,
        &[0x48, 0x8B, 0x05, 0x51, 0x01, 0x51, 0x09, 0xF3, 0x48, 0x0F, 0xBC, 0xC8],
    ),
    (
        LOCK + MASK + MASK_IS.len(),
        &[
            0xF0, 0x48, 0x0F, 0xB1, 0x15, 0x36, 0x01, 0x51, 0x09, 0x75, 0xE3, 0xC1, 0xE1, 0x05,
            0x48, 0x8D, 0x05, 0xE2, 0xFD, 0x50, 0x09, 0x48, 0x8D, 0x84, 0x01, 0x40, 0x01, 0x00,
            0x00, 0xC3,
        ],
    ),
];

const REACHES: u8 = 31;

static MANY: AtomicU64 = AtomicU64::new(0);
static NO_EVENT: AtomicU64 = AtomicU64::new(0);
static NO_LOCK: AtomicU64 = AtomicU64::new(0);

extern "system" fn event(at: u32) {
    if at < 64 {
        if let Some(count) = super::worth_a_line(&MANY) {
            tracing::info!(
                count,
                at_once = at + 1,
                "title guard events: so many groups of jobs that the title would lose eight events"
            );
        }
        return;
    }
    if let Some(count) = super::worth_a_line(&NO_EVENT) {
        tracing::warn!(
            count,
            "title guard events: every event is taken, a group of jobs waits for one"
        );
    }
    std::thread::yield_now();
}

extern "system" fn lock(_: u32) {
    if let Some(count) = super::worth_a_line(&NO_LOCK) {
        tracing::warn!(
            count,
            "title guard events: every lock is taken, a queue waits for one"
        );
    }
    std::thread::yield_now();
}

fn clear_one(told: usize) -> Vec<u8> {
    const BLSR: [u8; 5] = [0xC4, 0xE2, 0xE8, 0xF3, 0xC8];
    let mut stub = vec![0x83, 0xF9, REACHES, 0x73, 0x06];
    stub.extend(BLSR);
    stub.push(0xC3);
    stub.extend([0x50, 0x51, 0x48, 0x83, 0xEC, 0x20, 0x48, 0xB8]);
    stub.extend((told as u64).to_le_bytes());
    stub.extend([0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x20, 0x59, 0x58]);
    stub.extend(BLSR);
    stub.extend([0x72, 0x01, 0xC3]);
    stub.extend([0x48, 0x83, 0x2C, 0x24, MASK as u8 + 5, 0xC3]);
    stub
}

/// # Safety
/// As [`super::install`], for the build the addresses are from.
pub(super) unsafe fn place(base: usize) -> Result<(), DetourError> {
    // SAFETY: compared first, all of both functions.
    unsafe {
        super::compare(base, &AROUND)?;
        super::compare(base, &[(EVENT + MASK, &MASK_IS), (LOCK + MASK, &MASK_IS)])?;
        rafx_loader::call_stub(base + EVENT + MASK, &MASK_IS, &clear_one(event as *const () as usize))?;
        rafx_loader::call_stub(base + LOCK + MASK, &MASK_IS, &clear_one(lock as *const () as usize))
    }
}

#[cfg(all(test, windows))]
pub(super) mod tests {
    use super::super::testing::Image;
    use super::*;
    use std::sync::atomic::Ordering::{Relaxed, SeqCst};
    use std::time::Duration;

    const EVENTS_FREE: usize = 0x9FE_5F00;
    const LOCKS_FREE: usize = 0x9FE_5F08;
    const EVENTS: usize = 0x9FE_5BC0;
    const LOCKS: usize = 0x9FE_5D00;

    fn title() -> Image {
        let image = Image::new();
        for (at, bytes) in AROUND
            .into_iter()
            .chain([(EVENT + MASK, &MASK_IS[..]), (LOCK + MASK, &MASK_IS[..])])
        {
            image.write(at, bytes);
        }
        image.write(EVENTS_FREE, &[0; 16]);
        image
    }

    #[derive(Clone, Copy)]
    struct Lent {
        take: extern "system" fn() -> usize,
        free: &'static AtomicU64,
        table: usize,
        bytes: usize,
    }

    impl Lent {
        fn take(self) -> usize {
            ((self.take)() - self.table) / self.bytes
        }
    }

    fn lent(base: usize) -> [Lent; 2] {
        // SAFETY: the title's functions or the same bytes.
        unsafe {
            [
                Lent {
                    take: std::mem::transmute::<usize, extern "system" fn() -> usize>(base + EVENT),
                    free: &*((base + EVENTS_FREE) as *const AtomicU64),
                    table: base + EVENTS,
                    bytes: 8,
                },
                Lent {
                    take: std::mem::transmute::<usize, extern "system" fn() -> usize>(base + LOCK),
                    free: &*((base + LOCKS_FREE) as *const AtomicU64),
                    table: base + LOCKS,
                    bytes: 0x20,
                },
            ]
        }
    }

    fn takes(base: usize) {
        let [event, lock] = lent(base);
        event.free.store((1 << 40) - 1, SeqCst);
        let taken: Vec<_> = (0..31).map(|_| event.take()).collect();
        assert_eq!(taken, Vec::from_iter(0..31));
        assert_eq!(event.free.load(SeqCst), 0x1FF << 31);
        assert_eq!(event.take(), 31);
        assert_eq!(event.free.load(SeqCst), 0, "the last eight went with it");
        assert_eq!((event.take(), lock.take()), (64, 64), "none left");

        // SAFETY: no other thread runs this code.
        unsafe { place(base) }.unwrap();
        for (kind, count) in [(event, 40), (lock, 16)] {
            let all = (1u64 << count) - 1;
            kind.free.store(all, SeqCst);
            for n in 0..count {
                assert_eq!(kind.take(), n);
                assert_eq!(kind.free.load(SeqCst), all & !((2 << n) - 1), "{n}");
            }
            let waits = std::thread::spawn(move || kind.take());
            std::thread::sleep(Duration::from_millis(20));
            assert!(!waits.is_finished());
            kind.free.fetch_or(1 << (count - 1), SeqCst);
            assert_eq!(waits.join().unwrap(), count - 1);
            assert_eq!(kind.free.load(SeqCst), 0);
        }
    }

    #[test]
    fn each_is_taken_once_and_one_more_waits() {
        let image = title();
        let before = [&MANY, &NO_EVENT, &NO_LOCK].map(|n| n.load(Relaxed));
        takes(image.base());
        let after = [&MANY, &NO_EVENT, &NO_LOCK].map(|n| n.load(Relaxed));
        assert!(after[0] - before[0] >= 10);
        assert!(after[1] > before[1] && after[2] > before[2]);
    }

    #[test]
    fn many_threads_never_share_one() {
        let image = title();
        // SAFETY: code of this test, in memory of its own.
        unsafe { place(image.base()) }.unwrap();
        for (kind, count) in lent(image.base()).into_iter().zip([40usize, 16]) {
            kind.free.store((1 << count) - 1, SeqCst);
            let held = [const { AtomicU64::new(0) }; 40];
            let shared = AtomicU64::new(0);
            std::thread::scope(|scope| {
                for _ in 0..9 {
                    scope.spawn(|| {
                        for _ in 0..500 {
                            let mine: Vec<_> = (0..count / 8).map(|_| kind.take()).collect();
                            for &at in &mine {
                                shared.fetch_add(held[at].swap(1, SeqCst), SeqCst);
                            }
                            for at in mine {
                                held[at].store(0, SeqCst);
                                kind.free.fetch_or(1 << at, SeqCst);
                            }
                        }
                    });
                }
            });
            assert_eq!(
                (shared.load(SeqCst), kind.free.load(SeqCst)),
                (0, (1 << count) - 1)
            );
        }
    }

    #[test]
    fn other_bytes_in_either_function_change_nothing() {
        for at in AROUND
            .iter()
            .map(|&(at, _)| at)
            .chain([EVENT + MASK, LOCK + MASK])
        {
            let image = title();
            image.write(at, &[0x90]);
            let before = (image.read(EVENT, 0x30), image.read(LOCK, 0x37));
            // SAFETY: as above.
            assert!(matches!(
                unsafe { place(image.base()) },
                Err(DetourError::OtherCode(there)) if there == image.base() + at
            ));
            assert_eq!((image.read(EVENT, 0x30), image.read(LOCK, 0x37)), before);
        }
    }
}
