// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from sanzaru-js/Bedrock (`crates/larp-gpu/src/cardlost.rs`, GPL-3.0-or-later).

//! What a run that loses the graphics card leaves for the next one.
//!
//! DRED (`SetAutoBreadcrumbsEnablement` / `SetPageFaultEnablement`) has to be
//! enabled before `D3D12CreateDevice` runs. When a run loses the device or
//! hangs, this writes a marker file (`gpu-lost.txt`) beside temp data; the
//! next start consumes it once and asks for light hardware DRED
//! (`RAFX_D3D12_DRED=light`) unless `RAFX_D3D12_DRED` is already set.
//!
//! `RAFX_LOSS_DETAILS=0` disables leaving or consuming the marker.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const NOTE: &str = "The last game lost the graphics card. The next one records hardware DRED details \
                    (as with RAFX_D3D12_DRED=light) and deletes this file.\r\n";

/// Where this run leaves its marker file.
static MARK: OnceLock<PathBuf> = OnceLock::new();
/// Whether the prior run lost the card, so this start enables light DRED once.
static DUE: AtomicBool = AtomicBool::new(false);

fn enabled() -> bool {
    crate::enabled_by_default("RAFX_LOSS_DETAILS")
}

/// Must be called at startup before the D3D12 device is created.
pub fn begin_run(mark: PathBuf) {
    let on = enabled();
    if taken(&mark) && on && std::env::var_os("RAFX_D3D12_DRED").is_none() {
        DUE.store(true, Relaxed);
        tracing::info!(
            "device-removed data (DRED): the last game lost the graphics card, so this one records light DRED once \
             (RAFX_LOSS_DETAILS)"
        );
    }
    if on {
        let _ = MARK.set(mark);
    }
}

/// Consumes `mark`; returns true only if deletion succeeded so a read-only file
/// cannot trap every subsequent start in DRED.
fn taken(mark: &Path) -> bool {
    fs::remove_file(mark).is_ok()
}

/// Fallback DRED mode for this run when `RAFX_D3D12_DRED` is unset.
pub(crate) fn details() -> Option<OsString> {
    DUE.load(Relaxed).then(|| "light".into())
}

/// Records that the current run ended due to device removal or hang.
pub(crate) fn leave() -> bool {
    MARK.get().is_some_and(|mark| left(mark))
}

fn left(mark: &Path) -> bool {
    fs::write(mark, NOTE).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_mark(name: &str, test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!("rafx-card-lost-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        test(&dir.join("gpu-lost.txt"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lost_card_is_told_to_one_start_and_no_more() {
        with_mark("once", |mark| {
            assert!(!taken(mark), "nothing was lost yet");
            assert!(left(mark) && left(mark));
            assert!(fs::read_to_string(mark).unwrap().contains("RAFX_D3D12_DRED=light"));
            assert!(taken(mark));
            assert!(!mark.exists() && !taken(mark));
        });
    }

    #[test]
    fn a_file_that_cannot_be_deleted_or_written_asks_for_nothing() {
        with_mark("stays", |mark| {
            fs::create_dir(mark).unwrap();
            assert!(!taken(mark) && !left(mark));
            fs::remove_dir(mark).unwrap();
        });
    }

    #[test]
    fn without_a_run_nothing_is_recorded_or_left() {
        assert_eq!(details(), None);
        assert!(!leave());
    }
}
