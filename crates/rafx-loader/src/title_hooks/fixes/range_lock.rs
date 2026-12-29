//! Serializes concurrent shared-buffer range resizes on one object under the allocator lock.
//! Adapted from `lewisdoesstuff/qfv` (`fixes/range_lock.rs`, GPL-3.0-or-later).

use super::super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "range-lock",
    switch: "RAFX_FIX_RANGE_LOCK",
    class: Class::Fix,
    what: "object range resize serialized under allocator lock",
    plan,
    live: None,
    report: None,
};

const CALL: usize = 0x82_CD41;
const CALL_CODE: [u8; 5] = [0xE8, 0x3A, 0x36, 0x39, 0x00];
const RESIZE: usize = 0xBC_0380;
const LOCK: usize = 0x76B_8E70;
const STEP: usize = 0xBC_04D8;
const STEP_CODE: [u8; 7] = [0x48, 0x8D, 0x0D, 0x91, 0x89, 0xAF, 0x06];
const TAKE: usize = 0x4B40;
const GIVE: usize = 0x4D9_DAB0;

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("range allocator's lock", STEP, &STEP_CODE)?;
    d.retarget("range resize", CALL, CALL_CODE, resize as *const () as usize)?;
    Ok("under one lock".into())
}

extern "win64" fn resize(object: usize, bytes: u32, slots: usize) -> usize {
    unsafe {
        let take: extern "win64" fn(usize) = std::mem::transmute(title(TAKE));
        let give: extern "win64" fn(usize) = std::mem::transmute(title(GIVE));
        let run: extern "win64" fn(usize, u32, usize) -> usize = std::mem::transmute(title(RESIZE));
        take(title(LOCK));
        let range = run(object, bytes, slots);
        give(title(LOCK));
        range
    }
}
