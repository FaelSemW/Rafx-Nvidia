//! The phone's photo is taken once its shutter flash has faded, at any frame rate.
//!
//! `RAFX_PHOTO_FLASH=0` takes the photo when the title does.
//!
//! Ported from PengVIn 0.3.2 by joshdude via Bedrock (`apps/larp/src/photo_flash.rs`, GPL-3.0-or-later).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

use crate::sites::{self, Site};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| sites::env_on("RAFX_PHOTO_FLASH"))
}

const OPACITY: usize = 0x1_0ff0;
const FLASH: Site = (
    0x17c_1aa2,
    &[
        0xc5, 0xf8, 0x28, 0x87, 0xe0, 0x0f, 0x01, 0x00, 0xc5, 0xfa, 0x10, 0x97, 0xf0, 0x0f, 0x01,
        0x00,
    ],
);

const CALL: usize = 0x17c_1b25;
const CALLED: [u8; 5] = [0xe8, 0xa6, 0xe9, 0x0f, 0x01];
const COPY: usize = 0x28c_04d0;

const STATE: usize = 0x78d_545c;
const ASKED: u32 = 2;
const TEST: Site = (
    0x262_7810,
    &[0x83, 0x3d, 0x45, 0xdc, 0x2a, 0x05, 0x02, 0x0f, 0x94, 0xc0, 0xc3],
);

const FADED: f32 = 0.004;
const MOST: u32 = 45;

static BASE: AtomicUsize = AtomicUsize::new(0);
static WAITED: AtomicU32 = AtomicU32::new(0);

/// # Safety
/// The image for `hash`, of `size` bytes, is mapped at `base` for as long as the process lives,
/// and no title thread runs yet.
pub unsafe fn install(hash: &str, base: usize, size: usize) -> Result<(), String> {
    if !on() {
        return Ok(());
    }
    if hash != BUILD {
        tracing::warn!("hook: the phone's photo does not wait for its flash: not the build it knows");
        return Ok(());
    }
    // SAFETY: the caller's.
    if let Some(at) = unsafe { sites::unlike(base, size, [FLASH, (CALL, &CALLED), TEST]) } {
        tracing::warn!(
            "hook: the phone's photo does not wait for its flash: other bytes at title+{at:x}"
        );
        return Ok(());
    }
    BASE.store(base, Relaxed);
    // SAFETY: a direct call of the title's function, compared above.
    match unsafe { rafx_loader::call_site(base + CALL, &CALLED, from_pass as *const () as usize) } {
        Ok(()) => tracing::info!("hook: the phone's photo waits for its flash to fade (title+{CALL:x})"),
        Err(error) => tracing::warn!(%error, "hook: the phone's photo does not wait for its flash"),
    }
    Ok(())
}

#[unsafe(naked)]
unsafe extern "system" fn from_pass() {
    core::arch::naked_asm!("mov rdx, rdi", "jmp {copy}", copy = sym copy);
}

unsafe extern "system" fn copy(context: usize, pass: usize) {
    let base = BASE.load(Relaxed);
    // SAFETY: the photo's state, a word of the image; the state the pass has just read the
    // flash from.
    let (state, opacity) =
        unsafe { (&*((base + STATE) as *const AtomicU32), ((pass + OPACITY) as *const f32).read()) };
    let asked = state.load(Relaxed) == ASKED;
    if waits(asked, opacity, &WAITED) {
        return;
    }
    // SAFETY: the function the call named, with its argument.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize)>(base + COPY)(context) }
}

fn waits(asked: bool, opacity: f32, waited: &AtomicU32) -> bool {
    if !asked {
        waited.store(0, Relaxed);
        return false;
    }
    let frames = waited.load(Relaxed);
    if opacity > FADED && frames < MOST {
        waited.store(frames + 1, Relaxed);
        return true;
    }
    waited.store(0, Relaxed);
    if opacity > FADED {
        tracing::warn!(
            frames,
            opacity,
            "photo: taken with its flash still over it, a photo waits no longer"
        );
    } else if frames != 0 {
        tracing::info!(frames, opacity, "photo: taken once its flash had faded");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(fps: f32, waits_for_flash: bool) -> (u32, f32) {
        let waited = AtomicU32::new(0);
        (8..)
            .map(|frame| (frame, 0.5 * (1.0 - frame as f32 / fps / 0.2).max(0.0)))
            .find(|&(_, opacity)| !waits_for_flash || !waits(true, opacity, &waited))
            .expect("it is taken in the end")
    }

    #[test]
    fn a_photo_has_no_flash_at_any_rate() {
        assert_eq!(photo(30.0, false), (8, 0.0), "the console's");
        assert!(photo(60.0, false).1 > 0.1, "the veil");
        for (fps, frame) in [(30.0, 8), (40.0, 8), (60.0, 12), (90.0, 18), (120.0, 24)] {
            let (at, opacity) = photo(fps, true);
            assert!(
                at == frame && opacity <= FADED,
                "{fps} frames a second: {at}, {opacity}"
            );
        }
    }

    #[test]
    fn a_photo_is_taken_whatever_stays_over_the_picture() {
        let waited = AtomicU32::new(0);
        assert_eq!((0..100).find(|_| !waits(true, 1.0, &waited)), Some(MOST));
        assert_eq!((0..100).find(|_| !waits(true, 1.0, &waited)), Some(MOST));
        assert!(!waits(true, f32::NAN, &waited));
    }

    #[test]
    fn frames_with_no_photo_asked_never_wait() {
        let waited = AtomicU32::new(0);
        assert!(waits(true, 0.3, &waited) && waits(true, 0.2, &waited));
        assert!(!waits(false, 0.1, &waited));
        assert_eq!(waited.load(Relaxed), 0);
    }

    #[unsafe(naked)]
    unsafe extern "system" fn pass_calls(context: usize, pass: usize) {
        core::arch::naked_asm!(
            "push rdi",
            "sub rsp, 0x20",
            "mov rdi, rdx",
            "call {call}",
            "add rsp, 0x20",
            "pop rdi",
            "ret",
            call = sym from_pass,
        );
    }

    #[test]
    fn the_call_hands_on_the_pass_and_the_copys_argument() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
            VirtualAlloc, VirtualFree,
        };
        // SAFETY: address space of this test's own.
        let (base, state) = unsafe {
            let base =
                VirtualAlloc(std::ptr::null(), STATE + 0x1000, MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(base, 0);
            for (at, protection) in [(STATE, PAGE_READWRITE), (COPY, PAGE_EXECUTE_READWRITE)] {
                assert!(!VirtualAlloc((base + at) as *const _, 16, MEM_COMMIT, protection).is_null());
            }
            ((base + COPY) as *mut [u8; 3]).write([0xff, 0x01, 0xc3]);
            (base, &*((base + STATE) as *const AtomicU32))
        };
        BASE.store(base, Relaxed);
        let mut pass = vec![0u32; OPACITY / 4 + 1];
        let mut copies = 0u32;
        let mut frame = |asked: u32, opacity: f32| {
            state.store(asked, Relaxed);
            pass[OPACITY / 4] = opacity.to_bits();
            // SAFETY: the pages above, and a pass state as long as what is read of it.
            unsafe { pass_calls(&raw mut copies as usize, pass.as_ptr() as usize) };
            // SAFETY: only the call above writes it.
            unsafe { (&raw const copies).read_volatile() }
        };
        assert_eq!(frame(0, 0.5), 1, "no photo asked");
        assert_eq!(frame(ASKED, 0.3), 1, "the flash shows");
        assert_eq!(frame(ASKED, 0.1), 1);
        assert_eq!(frame(ASKED, 0.0), 2, "it is gone");
        assert_eq!(frame(3, 0.2), 3, "the encoder's turn");
        // SAFETY: nothing of it is used after.
        unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
    }
}
