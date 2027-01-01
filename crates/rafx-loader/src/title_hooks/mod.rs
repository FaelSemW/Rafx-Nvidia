//! Load-time title CPU optimizations and binary crash/race fixes for build
//! `1.0.2.1` (`b99f876b74d4a77f`). Every edit checks expected bytes at its exact
//! RVA before patching and refuses cleanly on any mismatch.
//!
//! Adapted from `lewisdoesstuff/qfv` (`crates/victory-loader/src/title_hooks/mod.rs`,
//! GPL-3.0-or-later). Hooks that already exist in `rafx` (`wave_shadow` in
//! `rafx/copyback.rs`, `global_tables` in `rafx/hooks.rs`) or that alter visual
//! quality/LOD/population are intentionally excluded.

pub mod insn;
pub mod plan;

mod ctx_clear;
pub mod fixes;
mod insertq;
mod phase_order;
mod shared_table_race;
mod stream_late;
pub mod vram_budget;

#[cfg(all(test, target_arch = "x86_64"))]
mod exec;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

pub use plan::{Draft, Edit, Image, Plan, Refused};

pub const BUILD: &str = "b99f876b74d4a77f";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Parity,
    Tier,
    Fix,
}

pub struct Hook {
    pub name: &'static str,
    pub switch: &'static str,
    pub class: Class,
    pub what: &'static str,
    pub plan: fn(&mut Draft, &str) -> Result<String, Refused>,
    pub live: Option<&'static AtomicBool>,
    pub report: Option<fn() -> String>,
}

pub const HOOKS: &[&Hook] = &[
    &stream_late::HOOK,
    &ctx_clear::HOOK,
    &insertq::HOOK,
    &phase_order::HOOK,
    &vram_budget::HOOK,
    &fixes::mixer_lock::HOOK,
    &fixes::comp_null::HOOK,
    &fixes::frame_pool::HOOK,
    &fixes::reflect_free::HOOK,
    &fixes::range_lock::HOOK,
    &fixes::element_pool::HOOK,
    &fixes::highlight_masks::HOOK,
    &shared_table_race::HOOK,
];

const GROUP: &str = "RAFX_TITLE_HOOKS";

pub(crate) fn is_off(v: &str) -> bool {
    ["", "0", "off", "false", "no"]
        .iter()
        .any(|o| v.trim().eq_ignore_ascii_case(o))
}

pub(crate) fn is_on(v: &str) -> bool {
    ["1", "on", "true", "yes"]
        .iter()
        .any(|o| v.trim().eq_ignore_ascii_case(o))
}

pub fn asked(hook: &Hook, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if let Some(v) = env(hook.switch) {
        return (!is_off(&v)).then_some(v);
    }
    if fixes::by_default(hook, env) {
        return Some("1".to_owned());
    }
    let group = env(GROUP).is_none_or(|v| !is_off(&v));
    (hook.class == Class::Parity && group).then(|| "1".to_owned())
}

pub(crate) fn parity_asked(switch: &'static str) -> bool {
    let hook = Hook {
        name: "",
        switch,
        class: Class::Parity,
        what: "",
        plan: |_, _| Ok(String::new()),
        live: None,
        report: None,
    };
    asked(&hook, &|name| std::env::var(name).ok()).is_some()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    NotAsked,
    Planned { edits: std::ops::Range<usize>, says: String },
    Refused(Refused),
}

pub fn plan(image: Image, arena_at: usize, asked: &dyn Fn(&Hook) -> Option<String>) -> (Plan, Vec<Outcome>) {
    let mut plan = Plan::default();
    let mut outcomes = Vec::with_capacity(HOOKS.len());
    for hook in HOOKS {
        let Some(value) = asked(hook) else {
            outcomes.push(Outcome::NotAsked);
            continue;
        };
        let mut draft = Draft::new(image, arena_at, &plan);
        outcomes.push(match (hook.plan)(&mut draft, &value) {
            Ok(says) => {
                let (edits, arena) = draft.done();
                let from = plan.edits.len();
                plan.edits.extend(edits);
                plan.arena = arena;
                Outcome::Planned { edits: from..plan.edits.len(), says }
            }
            Err(why) => Outcome::Refused(why),
        });
    }
    (plan, outcomes)
}

static BASE: AtomicUsize = AtomicUsize::new(0);

pub fn set_title(base: usize) {
    BASE.store(base, Relaxed);
}

#[inline]
fn title(at: usize) -> usize {
    BASE.load(Relaxed) + at
}

static INSTALLED: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();

pub fn installed() -> &'static [&'static str] {
    INSTALLED.get().map_or(&[], Vec::as_slice)
}

/// Plans and writes every requested/default hook for `base` when `hash` matches `BUILD`.
///
/// # Safety
/// The image of `size` bytes remains mapped at `base`, imports are bound, and no title
/// thread is running yet.
#[cfg(windows)]
pub unsafe fn install_asked(base: usize, size: usize, hash: &str) {
    let env = |name: &str| std::env::var(name).ok();
    let want = |h: &Hook| asked(h, &env);
    if !HOOKS.iter().any(|h| want(h).is_some()) {
        tracing::info!("title hooks: all off ({GROUP}=0 or per-hook switch)");
        return;
    }
    if !hash.starts_with(BUILD) {
        tracing::warn!("title hooks: build hash does not match {BUILD}; none installed");
        return;
    }
    let Some(arena) = arena::Arena::near(base, size) else {
        tracing::warn!("title hooks: no free page within rel32 reach of image; none installed");
        return;
    };
    set_title(base);
    // SAFETY: caller upholds image lifetime.
    let image = unsafe { Image::mapped(base, size) };
    let (plan, outcomes) = plan(image, arena.address(), &want);
    if let Err(why) = arena.seal(&plan.arena) {
        tracing::warn!("title hooks: {why}; none installed");
        return;
    }
    let mut names = Vec::new();
    for (hook, outcome) in HOOKS.iter().zip(&outcomes) {
        let (switch, what) = (hook.switch, hook.what);
        match outcome {
            Outcome::NotAsked => {}
            Outcome::Refused(Refused::NotNeeded(why)) => {
                tracing::info!(switch, why, "title hook {}: not needed", hook.name);
            }
            Outcome::Refused(why) => {
                tracing::warn!(switch, ?why, "title hook {}: skipped", hook.name);
            }
            Outcome::Planned { edits, says } => {
                let edits = &plan.edits[edits.clone()];
                // SAFETY: verified against mapped image before title execution begins.
                if let Err(why) = unsafe { write(base, edits) } {
                    tracing::warn!(switch, why, "title hook {}: write failed", hook.name);
                    continue;
                }
                let at: Vec<String> = edits.iter().map(|e| format!("+{:#x}", e.at)).collect();
                let at = at.join(" ");
                tracing::info!(switch, class = ?hook.class, %at, what, "title hook {}: in ({says})", hook.name);
                names.push(hook.name);
            }
        }
    }
    let _ = INSTALLED.set(names);
    report_thread();
}

#[cfg(windows)]
unsafe fn poke(at: usize, bytes: &[u8]) -> Result<(), &'static str> {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut old = 0u32;
    // SAFETY: mapped image slice validated against image size.
    if unsafe { VirtualProtect(at as *const _, bytes.len(), PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
        return Err("VirtualProtect failed");
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        VirtualProtect(at as *const _, bytes.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, bytes.len());
    }
    Ok(())
}

#[cfg(windows)]
unsafe fn write(base: usize, edits: &[Edit]) -> Result<(), &'static str> {
    for (i, e) in edits.iter().enumerate() {
        if let Err(why) = unsafe { poke(base + e.at, &e.new) } {
            for prev in &edits[..i] {
                let _ = unsafe { poke(base + prev.at, &prev.old) };
            }
            return Err(why);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn report_thread() {
    use std::time::Duration;
    let hooks: Vec<&'static Hook> = HOOKS
        .iter()
        .copied()
        .filter(|h| installed().contains(&h.name) && h.report.is_some())
        .collect();
    if hooks.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("rafx-title-hooks".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(10));
                for hook in &hooks {
                    if let Some(report) = hook.report {
                        tracing::info!("title hook {}: {}", hook.name, report());
                    }
                }
            }
        });
}

#[cfg(windows)]
mod arena {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    const SIZE: usize = 0x4000;

    pub(super) struct Arena(*mut u8);

    impl Arena {
        pub(super) fn near(base: usize, size: usize) -> Option<Arena> {
            crate::tls::near_block(base, size, SIZE).ok().map(Arena)
        }

        pub(super) fn address(&self) -> usize {
            self.0 as usize
        }

        pub(super) fn seal(self, code: &[u8]) -> Result<(), &'static str> {
            if code.len() > SIZE {
                return Err("hooks code exceeds arena page");
            }
            let mut old = 0;
            unsafe {
                std::ptr::copy_nonoverlapping(code.as_ptr(), self.0, code.len());
                if VirtualProtect(self.0.cast(), SIZE, PAGE_EXECUTE_READ, &mut old) == 0 {
                    return Err("VirtualProtect(PAGE_EXECUTE_READ) failed on hooks arena");
                }
                FlushInstructionCache(GetCurrentProcess(), self.0.cast(), SIZE);
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn a_hooks_own_switch_wins_over_the_group() {
        fn lookup(hook: &Hook, pairs: &[(&str, &str)]) -> Option<String> {
            asked(hook, &|k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| String::from(*v)))
        }
        assert!(lookup(&ctx_clear::HOOK, &[(GROUP, "0")]).is_none());
        assert_eq!(lookup(&ctx_clear::HOOK, &[(GROUP, "0"), ("RAFX_PATCH_CTX_CLEAR", "1")]), Some("1".into()));
        assert!(lookup(&ctx_clear::HOOK, &[("RAFX_PATCH_CTX_CLEAR", "0")]).is_none());
        assert!(lookup(&stream_late::HOOK, &[]).is_none());
        assert_eq!(lookup(&stream_late::HOOK, &[("RAFX_HOOK_STREAM_LATE", "1")]), Some("1".into()));
        assert_eq!(lookup(&shared_table_race::HOOK, &[]), Some("1".into()));
        assert!(lookup(&shared_table_race::HOOK, &[(GROUP, "0")]).is_none());
        assert_eq!(
            lookup(&shared_table_race::HOOK, &[("RAFX_FIX_SHARED_TABLE_RACE", "count")]),
            Some("count".into())
        );
    }

    #[test]
    fn every_hook_has_its_own_name_and_switch() {
        let mut names = HashSet::new();
        let mut switches = HashSet::new();
        for h in HOOKS {
            assert!(names.insert(h.name), "duplicate name {}", h.name);
            assert!(switches.insert(h.switch), "duplicate switch {}", h.switch);
            assert!(h.switch.starts_with("RAFX_"), "switch {}", h.switch);
        }
    }
}
