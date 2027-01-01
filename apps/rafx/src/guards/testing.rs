//! Memory laid out as the title's, with only what a test writes in it.

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
};

const SPAN: usize = 0x1000_0000;

pub(super) struct Image {
    base: usize,
    _alone: Option<std::sync::MutexGuard<'static, ()>>,
}

static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
thread_local! {
    static HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Image {
    pub(super) fn new() -> Self {
        let alone = (!HERE.replace(true))
            .then(|| ALONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        // SAFETY: addresses only, no memory yet.
        let base = unsafe {
            VirtualAlloc(std::ptr::null(), SPAN, MEM_RESERVE, PAGE_EXECUTE_READWRITE)
        } as usize;
        assert_ne!(base, 0);
        Self { base, _alone: alone }
    }

    pub(super) fn base(&self) -> usize {
        self.base
    }

    pub(super) fn write(&self, at: usize, bytes: &[u8]) {
        assert!(at + bytes.len() <= SPAN);
        // SAFETY: inside the span.
        unsafe {
            assert!(
                !VirtualAlloc(
                    (self.base + at) as _,
                    bytes.len(),
                    MEM_COMMIT,
                    PAGE_EXECUTE_READWRITE
                )
                .is_null()
            );
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), (self.base + at) as *mut u8, bytes.len());
        }
    }

    pub(super) fn read(&self, at: usize, len: usize) -> Vec<u8> {
        // SAFETY: committed, by contract.
        unsafe { std::slice::from_raw_parts((self.base + at) as *const u8, len) }.to_vec()
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        if self._alone.is_some() {
            HERE.set(false);
        }
        // SAFETY: reserved by `new`, given back once.
        unsafe { VirtualFree(self.base as _, 0, MEM_RELEASE) };
    }
}
