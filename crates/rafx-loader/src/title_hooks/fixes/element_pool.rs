//! Redirects full element-pool trap to the function's existing clean "none" return path.
//! Adapted from `lewisdoesstuff/qfv` (`fixes/element_pool.rs`, GPL-3.0-or-later).

use super::super::{Class, Draft, Hook, Refused};

pub static HOOK: Hook = Hook {
    name: "element-pool",
    switch: "RAFX_FIX_ELEMENT_POOL",
    class: Class::Fix,
    what: "full element pool returns none instead of trapping",
    plan,
    live: None,
    report: None,
};

const EMPTY: usize = 0xC3_25E3;
const EMPTY_CODE: [u8; 2] = [0x74, 0x5D];
const NONE: usize = 0xC3_263B;
const NONE_CODE: [u8; 7] = [0x31, 0xFF, 0xE9, 0xA6, 0x00, 0x00, 0x00];

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("element: none", NONE, &NONE_CODE)?;
    let new = [EMPTY_CODE[0], (NONE - (EMPTY + 2)) as u8];
    d.code("element pool is full", EMPTY, &EMPTY_CODE, &new)?;
    Ok("full pool returns none".into())
}
