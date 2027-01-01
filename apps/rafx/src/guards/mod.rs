//! Guards against faults of game version 1.0.2.1 itself (places where its
//! own code reads an object that is gone, runs out of room or counts past
//! sixteen bits, excluding `pool`, `frames` and `kind` already installed by
//! `rafx_loader::title_hooks::fixes`).
//!
//! Adapted from Bedrock (`apps/larp/src/guards/mod.rs`, GPL-3.0-or-later).

mod child;
mod distances;
mod entries;
mod events;
mod motion;
mod records;
mod scripts;
mod sounds;
mod tasks;
#[cfg(all(test, windows))]
mod testing;

use std::sync::atomic::{AtomicU64, Ordering};

use rafx_loader::DetourError;

/// BLAKE3 of the title the addresses are for.
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

struct Guard {
    name: &'static str,
    env: &'static str,
    place: unsafe fn(usize) -> Result<(), DetourError>,
}

static GUARDS: [Guard; 9] = [
    Guard { name: "child", env: "RAFX_GUARD_CHILD", place: child::place },
    Guard { name: "motion", env: "RAFX_GUARD_MOTION", place: motion::place },
    Guard { name: "records", env: "RAFX_GUARD_RECORDS", place: records::place },
    Guard { name: "events", env: "RAFX_GUARD_EVENTS", place: events::place },
    Guard { name: "scripts", env: "RAFX_GUARD_SCRIPTS", place: scripts::place },
    Guard { name: "distances", env: "RAFX_GUARD_DISTANCES", place: distances::place },
    Guard { name: "entries", env: "RAFX_GUARD_ENTRIES", place: entries::place },
    Guard { name: "tasks", env: "RAFX_GUARD_TASKS", place: tasks::place },
    Guard { name: "sounds", env: "RAFX_GUARD_SOUNDS", place: sounds::place },
];

/// # Safety
/// The image for `hash` is mapped at `base` and no title thread runs yet.
pub(super) unsafe fn install(hash: &str, base: usize) {
    if hash != BUILD {
        tracing::info!("title guards: none, this is not the title they know");
        return;
    }
    let (mut on, mut off) = (Vec::new(), Vec::new());
    for guard in &GUARDS {
        if !crate::sites::env_on(guard.env) {
            off.push(guard.name);
            continue;
        }
        // SAFETY: the caller's promise, for the build the addresses are from.
        match unsafe { (guard.place)(base) } {
            Ok(()) => on.push(guard.name),
            Err(error) => tracing::warn!(
                %error,
                "title guard {}: not placed, the title's code stays as it is",
                guard.name
            ),
        }
    }
    tracing::info!(?on, ?off, "title guards");
}

/// # Safety
/// The title is mapped at `base`.
unsafe fn compare(base: usize, sites: &[(usize, &[u8])]) -> Result<(), DetourError> {
    for &(at, bytes) in sites {
        // SAFETY: inside the mapped title, by contract.
        if unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) } != bytes {
            return Err(DetourError::OtherCode(base + at));
        }
    }
    Ok(())
}

fn worth_a_line(count: &AtomicU64) -> Option<u64> {
    let n = count.fetch_add(1, Ordering::Relaxed) + 1;
    n.is_power_of_two().then_some(n)
}

fn call(to: usize) -> Vec<u8> {
    let mut code = vec![0x48, 0x83, 0xEC, 0x28, 0x48, 0xB8];
    code.extend((to as u64).to_le_bytes());
    code.extend([0xFF, 0xD0, 0x48, 0x83, 0xC4, 0x28]);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_title_is_left_alone() {
        // SAFETY: nothing is touched, which is what this checks.
        unsafe {
            install(
                "0000000000000000000000000000000000000000000000000000000000000000",
                0x1000,
            )
        };
    }

    #[test]
    fn a_count_is_told_at_powers_of_two() {
        let count = AtomicU64::new(0);
        let told: Vec<_> = (0..20).filter_map(|_| worth_a_line(&count)).collect();
        assert_eq!(told, [1, 2, 4, 8, 16]);
    }

    #[test]
    fn each_guard_has_a_switch_of_its_own() {
        let mut names: Vec<_> = GUARDS.iter().map(|g| g.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), GUARDS.len());
    }
}
