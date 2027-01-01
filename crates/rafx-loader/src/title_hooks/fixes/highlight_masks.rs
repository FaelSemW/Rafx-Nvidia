// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted from `lewisdoesstuff/qfv` (`crates/victory-loader/src/title_hooks/fixes/highlight_masks.rs`,
// initial fix by Aspect12 PR #25, upgraded in `94aaed3` to write direct output-resolution masks in TAA2U).

//! Series S highlight masks (focus view, throw arc, vehicle scan, shop weapons)
//! are written directly at full output resolution under the title's own upscaler (`TAA2U`).
//!
//! When upscaling on Series S (`is_upscaling()` true), `bind_mask_resources` bound
//! `u17`/`u19` to smaller scene-size scratch UAVs instead of `[scene + 0x78]` and
//! `[scene + 0x90]`, leaving the composite reading unwritten targets. This hook:
//! 1. Reports `is_upscaling() == 0` during `BIND_CALL` so `TAA2U:CS_TAA2_Resolve`
//!    writes full-resolution highlight masks directly to `[scene + 0x78/0x90]`;
//! 2. On active frames during `HISTORY_CALL`, binds scene-size scratch UAVs, runs
//!    `CS_TAA2_EntityMask`, and runs `CS_TAA2_CopyEntityMask` without a WAW race;
//! 3. Invokes `HISTORY_HELPER` with `is_upscaling() == 0` so `[scene + 0x70/0x88]`
//!    transition cleanly back to SRV state (`0x103`) before compositing.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::super::{Class, Draft, Hook, Refused, title};

pub static HOOK: Hook = Hook {
    name: "highlight-masks",
    switch: "RAFX_FIX_HIGHLIGHT_MASKS",
    class: Class::Fix,
    what: "a Series S's highlight masks are filled at full output size under the title's own upscaler",
    plan,
    live: None,
    report: Some(report),
};

const BIND_CALL: usize = 0x28F_356B;
const BIND_CALL_CODE: [u8; 5] = [0xE8, 0xC0, 0x26, 0x98, 0xFE];
const BIND_FN: usize = 0x127_5C30;
const BIND_FN_CODE: [u8; 11] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30,
];
const BIND_UPSCALE_CALL: usize = 0x127_62B8;
const BIND_UPSCALE_CALL_CODE: [u8; 5] = [0xE8, 0x63, 0x43, 0x4E, 0x04];
const IS_UPSCALING: usize = 0x575_A620;
const IS_UPSCALING_CODE: [u8; 12] = [
    0x8B, 0x05, 0xD2, 0x46, 0x2A, 0x04, 0x8B, 0x0D, 0x30, 0x1F, 0x88, 0x03,
];
const HISTORY_CALL: usize = 0x28F_3B30;
const HISTORY_CALL_CODE: [u8; 5] = [0xE8, 0x2B, 0xD8, 0xFF, 0xFF];
const HISTORY: usize = 0x28F_1360;
const HISTORY_CODE: [u8; 8] = [0x48, 0x83, 0xEC, 0x28, 0x80, 0x79, 0x3E, 0x00];
const HISTORY_HELPER: usize = 0x28F_13A0;
const HISTORY_HELPER_CODE: [u8; 9] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38];
const HISTORY_UPSCALE_CALL: usize = 0x28F_13E0;
const HISTORY_UPSCALE_CALL_CODE: [u8; 5] = [0xE8, 0x3B, 0x92, 0xE6, 0x02];
const MASK_DISPATCH: usize = 0x28F_1790;
const MASK_DISPATCH_CODE: [u8; 10] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x89, 0xD3];
const IS_SERIES_S: usize = 0x7_5140;
const IS_SERIES_S_CODE: [u8; 10] = [0x48, 0x83, 0xEC, 0x28, 0x8B, 0x0D, 0xE2, 0x39, 0xD9, 0x06];

const RENDER_W: usize = 0x7B9_93B4;
const RENDER_H: usize = 0x7B9_93B8;
const HIST_0: usize = 0x7B9_93F0;
const HIST_1: usize = 0x7B9_9400;

static FILLED: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static DIRECT_UAV: Cell<bool> = const { Cell::new(false) };
    static USED_DIRECT: Cell<bool> = const { Cell::new(false) };
}

struct DirectGuard;

impl DirectGuard {
    fn enter() -> Self {
        DIRECT_UAV.with(|f| f.set(true));
        Self
    }
}

impl Drop for DirectGuard {
    fn drop(&mut self) {
        DIRECT_UAV.with(|f| f.set(false));
    }
}

fn plan(d: &mut Draft, _: &str) -> Result<String, Refused> {
    d.relies_on("mask resource bind", BIND_FN, &BIND_FN_CODE)?;
    d.relies_on("upscale size check", IS_UPSCALING, &IS_UPSCALING_CODE)?;
    d.relies_on("masks' history step", HISTORY, &HISTORY_CODE)?;
    d.relies_on("masks' history helper", HISTORY_HELPER, &HISTORY_HELPER_CODE)?;
    d.relies_on("masks' compute dispatch", MASK_DISPATCH, &MASK_DISPATCH_CODE)?;
    d.relies_on("console check", IS_SERIES_S, &IS_SERIES_S_CODE)?;
    d.retarget(
        "own upscaler's mask resource bind",
        BIND_CALL,
        BIND_CALL_CODE,
        bind_for_own as *const () as usize,
    )?;
    d.retarget(
        "mask UAV selection inside bind_mask_resources",
        BIND_UPSCALE_CALL,
        BIND_UPSCALE_CALL_CODE,
        is_upscaling_hook as *const () as usize,
    )?;
    d.retarget(
        "own upscaler's keeping of the masks' history",
        HISTORY_CALL,
        HISTORY_CALL_CODE,
        history_for_own as *const () as usize,
    )?;
    d.retarget(
        "mask SRV selection inside history helper",
        HISTORY_UPSCALE_CALL,
        HISTORY_UPSCALE_CALL_CODE,
        is_upscaling_hook as *const () as usize,
    )?;
    Ok("direct output-size masks in TAA2U with race-free scene-size history, on a Series S".into())
}

fn report() -> String {
    format!("{} frames' masks filled", FILLED.load(Relaxed))
}

unsafe fn output_views_ready(scene: usize) -> bool {
    let at = |off: usize| unsafe { *((scene + off) as *const usize) };
    let global = |rva: usize| unsafe { *(title(rva) as *const usize) };
    let dim = |rva: usize| unsafe { *(title(rva) as *const u32) };
    at(0x70) != 0
        && at(0x78) != 0
        && at(0x88) != 0
        && at(0x90) != 0
        && global(HIST_0) != 0
        && global(HIST_1) != 0
        && dim(RENDER_W) != 0
        && dim(RENDER_H) != 0
}

extern "win64" fn is_upscaling_hook() -> u8 {
    if DIRECT_UAV.with(Cell::get) {
        return 0;
    }
    // SAFETY: title's own `is_upscaling()` function takes no arguments.
    unsafe {
        let check: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_UPSCALING));
        check()
    }
}

extern "win64" fn bind_for_own(scene: usize) {
    // SAFETY: called on title thread with valid scene pointer from `BIND_CALL`.
    unsafe {
        let bind: extern "win64" fn(usize) = std::mem::transmute(title(BIND_FN));
        let is_series_s: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_SERIES_S));
        let is_upscaling: extern "win64" fn() -> u8 = std::mem::transmute(title(IS_UPSCALING));
        if scene != 0 && is_series_s() != 0 && is_upscaling() != 0 && output_views_ready(scene) {
            let _guard = DirectGuard::enter();
            bind(scene);
            USED_DIRECT.with(|f| f.set(true));
        } else {
            USED_DIRECT.with(|f| f.set(false));
            bind(scene);
        }
    }
}

extern "win64" fn history_for_own(scene: usize) {
    // SAFETY: called on title thread with valid scene pointer from `HISTORY_CALL`.
    unsafe {
        let history: extern "win64" fn(usize) = std::mem::transmute(title(HISTORY));
        if !USED_DIRECT.with(|f| f.replace(false)) {
            history(scene);
            return;
        }
        let reset = *((scene + 0x3E) as *const u8);
        let active = *((scene + 0x60) as *const u8);
        if reset == 0 && active == 1 {
            let bind: extern "win64" fn(usize) = std::mem::transmute(title(BIND_FN));
            let dispatch: extern "win64" fn(u32, u32, u32) =
                std::mem::transmute(title(MASK_DISPATCH));
            let w = *(title(RENDER_W) as *const u32);
            let h = *(title(RENDER_H) as *const u32);
            bind(scene);
            dispatch(3, w, h);
            history(scene);
        }
        let helper: extern "win64" fn(usize) = std::mem::transmute(title(HISTORY_HELPER));
        let _guard = DirectGuard::enter();
        helper(scene);
        FILLED.fetch_add(1, Relaxed);
    }
}
