//! Deduplicates aliased reflection buffers/views before target reset to prevent double-free.
//! Adapted from `lewisdoesstuff/qfv` (`fixes/reflect_free.rs`, GPL-3.0-or-later).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "reflect-double-free",
    switch: "RAFX_FIX_REFLECT_DOUBLE_FREE",
    class: Class::Fix,
    what: "a reset frees shared reflection buffers once",
    plan,
    live: None,
    report: Some(report),
};

const CALL: usize = 0x260_5A37;
const CALL_CODE: [u8; 5] = [0xE8, 0x34, 0x77, 0xF8, 0x00];
const RESET: usize = 0x358_D170;
const LISTS: [(usize, usize); 2] = [(0x876_E640, 0x876_E680), (0x876_E660, 0x876_E6A0)];
const ENTRIES: usize = 3;
const SHARED: usize = 0x1EE_CE61;
const SHARED_CODE: [u8; 14] = [
    0x48, 0x8D, 0x05, 0x18, 0x18, 0x88, 0x06, 0x48, 0x8D, 0x0D, 0xD1, 0x17, 0x88, 0x06,
];

static CLEARED: AtomicU64 = AtomicU64::new(0);

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("reflection buffers shared", SHARED, &SHARED_CODE)?;
    d.retarget("reflection buffers' reset", CALL, CALL_CODE, reset as *const () as usize)?;
    Ok(format!("{ENTRIES} buffers and views"))
}

fn report() -> String {
    format!("{} shared pointers deduplicated", CLEARED.load(Relaxed))
}

fn unshare(in_use: &mut [usize; ENTRIES], full: &[usize; ENTRIES]) -> u64 {
    let mut n = 0;
    for (a, b) in in_use.iter_mut().zip(full) {
        if *a != 0 && a == b {
            *a = 0;
            n += 1;
        }
    }
    n
}

extern "win64" fn reset() {
    for (in_use, full) in LISTS {
        let n = unsafe {
            unshare(
                &mut *(title(in_use) as *mut [usize; ENTRIES]),
                &*(title(full) as *const [usize; ENTRIES]),
            )
        };
        CLEARED.fetch_add(n, Relaxed);
    }
    let run: extern "win64" fn() = unsafe { std::mem::transmute(title(RESET)) };
    run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shared_entries_go() {
        let full = [10, 20, 30];
        let mut in_use = [10, 21, 30];
        assert_eq!(unshare(&mut in_use, &full), 2);
        assert_eq!((in_use, full), ([0, 21, 0], [10, 20, 30]));
    }
}
