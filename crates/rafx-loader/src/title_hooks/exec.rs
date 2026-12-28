#[cfg(test)]
pub(super) fn leak(code: &[u8]) -> usize {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
    };
    let at = unsafe {
        VirtualAlloc(std::ptr::null(), code.len(), MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE)
    };
    assert!(!at.is_null());
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), at.cast(), code.len()) };
    at as usize
}
