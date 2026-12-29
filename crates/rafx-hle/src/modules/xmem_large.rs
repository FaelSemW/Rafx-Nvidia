//! `RAFX_TITLE_LARGE_PAGES` (on by default, `=0` off): backs qualifying
//! `XMemVirtualAlloc(..., PAGES_2M)` pools in real 2 MiB host large pages
//! (`MEM_LARGE_PAGES`) when the Windows account holds `"Lock pages in memory"`
//! (`SeLockMemoryPrivilege`), falling back cleanly to 4 KiB pages otherwise.
//!
//! Adapted from `lewisdoesstuff/qfv` (`victory-hle/src/modules/xmem/large.rs`,
//! GPL-3.0-or-later).

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, GetLastError, HANDLE};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::Memory::{
    GetLargePageMinimum, MEM_COMMIT, MEM_EXTENDED_PARAMETER, MEM_LARGE_PAGES, MEM_RESERVE,
    PAGE_NOCACHE, PAGE_READWRITE, PAGE_WRITECOMBINE, VirtualAlloc2,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::{MEM_WRITE_WATCH, MIB, PAGES_2M, PAGES_64K_BIT};

const LARGE_PAGE_BYTES: usize = 2 * MIB;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !matches!(
            std::env::var("RAFX_TITLE_LARGE_PAGES").ok().as_deref().map(str::trim),
            Some("0" | "off" | "false")
        )
    })
}

/// Active `(base, end)` ranges allocated with `MEM_LARGE_PAGES`, for
/// `VirtualFree(MEM_RELEASE)` tracking and refusal diagnostics.
static POOLS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

fn pools() -> MutexGuard<'static, Vec<(usize, usize)>> {
    POOLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Forgets a large-page pool when the title releases its base via `VirtualFree`.
pub(crate) fn releasing(at: usize) {
    let mut live = pools();
    if let Some(pos) = live.iter().position(|&(base, _)| base == at) {
        live.swap_remove(pos);
    }
}

/// Logs an informative diagnostic if Windows refused a sub-range `VirtualFree` or
/// `VirtualProtect` inside a 2 MiB large-page pool.
pub(crate) fn refused(what: &str, at: usize, size: usize) {
    if at == 0 {
        return;
    }
    let in_pool = pools().iter().any(|&(base, end)| at >= base && at < end);
    if in_pool {
        tracing::error!(
            at = format_args!("{at:#x}"),
            size,
            "xmem: the host refused {what} inside a 2 MiB large-page pool; RAFX_TITLE_LARGE_PAGES=0 falls back to 4 KiB pages"
        );
    }
}

/// Only non-placeholder cached read-write committed 2 MiB-aligned pools qualify
/// (`PAGES_2M` without `PAGES_64K_BIT`, `MEM_RESERVE | MEM_COMMIT`, `PAGE_READWRITE`,
/// not `PAGE_NOCACHE` or `PAGE_WRITECOMBINE`).
pub(crate) fn fits(size: usize, asked_kind: u32, asked_protect: u32) -> bool {
    size > 0
        && size.is_multiple_of(LARGE_PAGE_BYTES)
        && asked_kind & (PAGES_2M | PAGES_64K_BIT) == PAGES_2M
        && asked_kind & (MEM_RESERVE | MEM_COMMIT) == (MEM_RESERVE | MEM_COMMIT)
        && (asked_protect & 0xff) == PAGE_READWRITE
        && asked_protect & (PAGE_NOCACHE | PAGE_WRITECOMBINE) == 0
}

/// Acquires `"Lock pages in memory"` (`SeLockMemoryPrivilege`) on the current
/// process token once; returns `true` iff the OS supports 2 MiB large pages and
/// the process holds the privilege.
fn privilege() -> bool {
    #[cfg(test)]
    if let Some(err) = tests::REFUSE.get() {
        let _ = err;
        return true;
    }
    let minimum = unsafe { GetLargePageMinimum() };
    if minimum != LARGE_PAGE_BYTES {
        tracing::info!(
            minimum_kb = minimum >> 10,
            "xmem: large pages disabled (host large-page minimum is not 2 MiB)"
        );
        return false;
    }
    let name: Vec<u16> = "SeLockMemoryPrivilege\0".encode_utf16().collect();
    // SAFETY: process pseudo-handle and stack structs outlive the Win32 calls.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: std::mem::zeroed(),
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let luid_ok = LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut tp.Privileges[0].Luid) != 0;
        let ok = if luid_ok {
            AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0
                && GetLastError() == ERROR_SUCCESS
        } else {
            false
        };
        CloseHandle(token);
        if !ok {
            tracing::info!(
                "xmem: 2 MiB title large pages unavailable (missing SeLockMemoryPrivilege \"Lock pages in memory\"); using 4 KiB pages"
            );
        } else {
            tracing::info!("xmem: 2 MiB title large pages enabled (RAFX_TITLE_LARGE_PAGES)");
        }
        ok
    }
}

fn ready() -> bool {
    #[cfg(not(test))]
    {
        static OK: OnceLock<bool> = OnceLock::new();
        *OK.get_or_init(|| enabled() && privilege())
    }
    #[cfg(test)]
    {
        enabled() && privilege()
    }
}

/// Attempts to allocate `size` bytes backed by 2 MiB host large pages (`MEM_LARGE_PAGES |
/// MEM_WRITE_WATCH`). Returns null on mismatch, missing privilege, or host allocation
/// failure so `XMemVirtualAlloc` cleanly falls back to standard 4 KiB pages.
pub(crate) fn reserve(
    size: usize,
    asked_kind: u32,
    asked_protect: u32,
    constrained: bool,
    parameter: *mut MEM_EXTENDED_PARAMETER,
) -> *mut c_void {
    if !fits(size, asked_kind, asked_protect) || !ready() {
        return std::ptr::null_mut();
    }
    #[cfg(test)]
    if let Some(err) = tests::REFUSE.get() {
        tracing::debug!(
            size_mb = size >> 20,
            error = err,
            "xmem: large-page reserve refused in test; falling back to 4 KiB"
        );
        return std::ptr::null_mut();
    }
    let ext_ptr = if constrained { parameter } else { std::ptr::null_mut() };
    let ext_count: u32 = if constrained { 1 } else { 0 };
    // SAFETY: parameter (when constrained) points to initialized MEM_ADDRESS_REQUIREMENTS.
    let at = unsafe {
        VirtualAlloc2(
            GetCurrentProcess(),
            std::ptr::null(),
            size,
            MEM_RESERVE | MEM_COMMIT | MEM_LARGE_PAGES | MEM_WRITE_WATCH,
            PAGE_READWRITE,
            ext_ptr,
            ext_count,
        )
    };
    if at.is_null() {
        // SAFETY: reading thread-local Win32 last error after null return.
        let err = unsafe { GetLastError() };
        tracing::info!(
            size_mb = size >> 20,
            error = err,
            "xmem: host refused 2 MiB large-page pool; falling back to 4 KiB pages"
        );
        return std::ptr::null_mut();
    }
    pools().push((at as usize, at as usize + size));
    tracing::info!(
        at = format_args!("{:p}", at),
        size_mb = size >> 20,
        "xmem: pool allocated in 2 MiB large pages (RAFX_TITLE_LARGE_PAGES)"
    );
    at
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use windows_sys::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_REMOVED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
    };
    use windows_sys::Win32::System::Memory::{
        GetWriteWatch, MEM_DECOMMIT, MEM_RELEASE, PAGE_READONLY, VirtualFree, VirtualProtect,
    };

    use super::super::{GRAPHICS, XMemVirtualAlloc};
    use super::*;

    thread_local! {
        pub(super) static REFUSE: Cell<Option<u32>> = const { Cell::new(None) };
    }

    const KIND: u32 = PAGES_2M | MEM_RESERVE | MEM_COMMIT;

    fn pool() -> *mut c_void {
        XMemVirtualAlloc(std::ptr::null_mut(), 4 * MIB, KIND, GRAPHICS | 0x3, 0x2_2004)
    }

    fn is_pool(at: *mut c_void) -> bool {
        pools().iter().any(|p| p.0 == at as usize)
    }

    fn written(at: *mut c_void) -> (Vec<usize>, u32) {
        let (mut found, mut count, mut grain) = ([0usize; 16], 16, 0);
        let failed = unsafe {
            GetWriteWatch(1, at, 4 * MIB, found.as_mut_ptr().cast(), &mut count, &mut grain)
        };
        assert_eq!(failed, 0, "write-watched");
        let pages = found[..count].iter().map(|p| p - at as usize).collect();
        (pages, grain)
    }

    fn works_in_4k(at: *mut c_void) {
        assert!(!at.is_null());
        assert_eq!(at as usize % LARGE_PAGE_BYTES, 0);
        assert!(!is_pool(at));
        written(at);
        unsafe { at.cast::<u8>().add(0x5010).write(1) };
        assert_eq!(written(at), (vec![0x5000], 0x1000));
        let part = at.cast::<u8>().wrapping_add(0x3000);
        let mut old = 0;
        assert_ne!(unsafe { VirtualProtect(part.cast(), 0x1000, PAGE_READONLY, &mut old) }, 0);
        assert_ne!(unsafe { VirtualProtect(part.cast(), 0x1000, PAGE_READWRITE, &mut old) }, 0);
        assert_eq!(old, PAGE_READONLY);
        assert_ne!(unsafe { VirtualFree(part.cast(), 0x1000, MEM_DECOMMIT) }, 0);
        assert_ne!(unsafe { VirtualFree(at, 0, MEM_RELEASE) }, 0);
    }

    fn give_up_the_right() {
        let name: Vec<u16> = "SeLockMemoryPrivilege\0".encode_utf16().collect();
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            assert_ne!(OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token), 0);
            let mut new = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: std::mem::zeroed(),
                    Attributes: SE_PRIVILEGE_REMOVED,
                }],
            };
            assert_ne!(LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut new.Privileges[0].Luid), 0);
            assert_ne!(
                AdjustTokenPrivileges(token, 0, &new, 0, std::ptr::null_mut(), std::ptr::null_mut()),
                0
            );
            CloseHandle(token);
        }
    }

    #[test]
    fn without_the_right_a_pool_is_made_in_4k_pages() {
        const CHILD: &str = "RAFX_TEST_NO_LOCK_RIGHT";
        if std::env::var_os(CHILD).is_some() {
            give_up_the_right();
            assert!(enabled());
            assert!(!privilege());
            works_in_4k(pool());
            for _ in 0..4 {
                works_in_4k(pool());
            }
            return;
        }
        let name = std::thread::current().name().unwrap().to_owned();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .env_remove("RAFX_TITLE_LARGE_PAGES")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn a_refused_pool_is_made_in_4k_pages() {
        for error in [1450u32, 8, 87] {
            REFUSE.set(Some(error));
            let at = pool();
            REFUSE.set(None);
            works_in_4k(at);
        }
        let at = pool();
        assert!(!at.is_null());
        if is_pool(at) {
            written(at);
            unsafe { at.cast::<u8>().add(LARGE_PAGE_BYTES + 0x5010).write(1) };
            assert_eq!(written(at), (vec![LARGE_PAGE_BYTES], LARGE_PAGE_BYTES as u32));
        }
        crate::modules::memory::VirtualFree(at, 0, MEM_RELEASE);
        assert!(!is_pool(at));
    }

    #[test]
    fn only_whole_cached_committed_pools_fit() {
        assert!(fits(1172 * MIB, KIND, 0x2_2004));
        assert!(!fits(2200 * MIB, KIND, 0x2404));
        assert!(!fits(LARGE_PAGE_BYTES, PAGES_2M | MEM_RESERVE, 4));
        assert!(!fits(LARGE_PAGE_BYTES, KIND | PAGES_64K_BIT, 4));
        assert!(!fits(563 * MIB, KIND, 4));
        assert!(!fits(LARGE_PAGE_BYTES, KIND, 2));
        assert!(!fits(LARGE_PAGE_BYTES, MEM_RESERVE | MEM_COMMIT, 4));
        assert!(!fits(0, KIND, 4));
    }
}
