//! Returns a 16-byte zero fallback when the unchecked component lookup returns null.
//! Adapted from `lewisdoesstuff/qfv` (`fixes/comp_null.rs`, GPL-3.0-or-later).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "comp-null",
    switch: "RAFX_FIX_COMP_NULL",
    class: Class::Fix,
    what: "missing unchecked component reads safely as zeros",
    plan,
    live: None,
    report: Some(report),
};

const LOOKUP: usize = 0x28C_D220;
const CALLS: [(usize, [u8; 5], &[u8]); 2] = [
    (0x56_EDA6, [0xE8, 0x75, 0xE4, 0x35, 0x02], &[0x8A, 0x40, 0x0E, 0x0F, 0xB6, 0xC0]),
    (0x28C_DEB8, [0xE8, 0x63, 0xF3, 0xFF, 0xFF], &[0x80, 0x78, 0x0F, 0x00, 0x75, 0x09, 0x31, 0xC0]),
];

static NOTHING: [u64; 2] = [0; 2];
static MISSING: AtomicU64 = AtomicU64::new(0);

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    for (at, call, reads) in CALLS {
        d.relies_on("component's reader", at + 5, reads)?;
        d.retarget("component lookup", at, call, lookup as *const () as usize)?;
    }
    Ok(format!("{} lookups", CALLS.len()))
}

fn report() -> String {
    format!("{} components were missing", MISSING.load(Relaxed))
}

fn answer(found: usize) -> usize {
    if found == 0 {
        MISSING.fetch_add(1, Relaxed);
        return NOTHING.as_ptr() as usize;
    }
    found
}

extern "win64" fn lookup(store: usize, entry: u32) -> usize {
    let find: extern "win64" fn(usize, u32) -> usize = unsafe { std::mem::transmute(title(LOOKUP)) };
    answer(find(store, entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_component_is_sixteen_zeros() {
        assert_eq!(answer(0x1234), 0x1234);
        let read = unsafe { *(answer(0) as *const [u8; 16]) };
        assert_eq!(read, [0; 16]);
    }
}
