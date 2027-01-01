//! Six upstream title crash/race fixes (`RAFX_TITLE_FIXES=0` or per-fix `RAFX_FIX_*=0`
//! disables). Adapted from `lewisdoesstuff/qfv` (`crates/victory-loader/src/title_hooks/fixes/mod.rs`,
//! GPL-3.0-or-later).

pub mod comp_null;
pub mod element_pool;
pub mod frame_pool;
pub mod highlight_masks;
pub mod mixer_lock;
pub mod range_lock;
pub mod reflect_free;

use super::{Class, Hook, is_off};

const GROUP: &str = "RAFX_TITLE_FIXES";

const ON: &[&str] = &[
    "vram-budget",
    "mixer-lock",
    "comp-null",
    "frame-pool-init",
    "reflect-double-free",
    "range-lock",
    "element-pool",
    "highlight-masks",
];

pub(super) fn by_default(hook: &Hook, env: &dyn Fn(&str) -> Option<String>) -> bool {
    match env(GROUP) {
        Some(v) if hook.class == Class::Fix => !is_off(&v),
        _ => ON.contains(&hook.name),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{HOOKS, asked};
    use super::*;

    #[test]
    fn group_controls_all_six_fixes() {
        let ask = |hook: &Hook, env: &[(&str, &str)]| {
            asked(hook, &|n| env.iter().find(|(k, _)| *k == n).map(|(_, v)| String::from(*v))).is_some()
        };
        let fixes = HOOKS.iter().filter(|h| h.class == Class::Fix);
        assert_eq!(fixes.clone().count(), 7);
        for h in HOOKS {
            let (fix, on) = (h.class == Class::Fix, ON.contains(&h.name));
            assert_eq!(ask(h, &[(GROUP, "1"), ("RAFX_TITLE_HOOKS", "0")]), fix || on, "{}", h.name);
            assert_eq!(ask(h, &[(GROUP, "0"), ("RAFX_TITLE_HOOKS", "0")]), !fix && on, "{}", h.name);
            assert!(!ask(h, &[(h.switch, "0")]), "{}", h.name);
        }
        assert!(ON.iter().all(|n| HOOKS.iter().any(|h| h.name == *n)));
    }
}
