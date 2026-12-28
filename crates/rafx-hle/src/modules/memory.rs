//! Memory protection and release wrappers forwarded to the host kernel.
//!
//! Used primarily so releasing a 2 MiB large-page `XMemVirtualAlloc` pool via
//! `VirtualFree(..., MEM_RELEASE)` clears `xmem_large`'s tracking table and any
//! unsupported sub-range protection/decommit call logs cleanly.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Memory as mem;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::core::BOOL;

use super::xmem::large;
use crate::{HleModule, hle_export};

pub extern "system" fn VirtualFree(address: *mut c_void, size: usize, kind: u32) -> BOOL {
    if kind & mem::MEM_RELEASE != 0 {
        large::releasing(address as usize);
    }
    // SAFETY: title arguments passed through to the host API.
    let ok = unsafe { mem::VirtualFree(address, size, kind) };
    if ok == 0 {
        large::refused("VirtualFree", address as usize, size);
    }
    ok
}

pub extern "system" fn VirtualFreeEx(
    process: HANDLE,
    address: *mut c_void,
    size: usize,
    kind: u32,
) -> BOOL {
    // SAFETY: pseudo-handle comparison; nothing to close.
    let ours = process == unsafe { GetCurrentProcess() };
    if ours && kind & mem::MEM_RELEASE != 0 {
        large::releasing(address as usize);
    }
    // SAFETY: title arguments passed through to the host API.
    let ok = unsafe { mem::VirtualFreeEx(process, address, size, kind) };
    if ours && ok == 0 {
        large::refused("VirtualFreeEx", address as usize, size);
    }
    ok
}

pub extern "system" fn VirtualProtect(
    address: *const c_void,
    size: usize,
    protect: u32,
    old: *mut u32,
) -> BOOL {
    // SAFETY: title arguments passed through to the host API.
    let ok = unsafe { mem::VirtualProtect(address, size, protect, old) };
    if ok == 0 {
        large::refused("VirtualProtect", address as usize, size);
    }
    ok
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "memory",
        dlls: &["api-ms-win-core-memory-*", "kernel32.dll", "kernelbase.dll"],
        exports: vec![
            hle_export!(VirtualFree),
            hle_export!(VirtualFreeEx),
            hle_export!(VirtualProtect),
        ],
    }
}
