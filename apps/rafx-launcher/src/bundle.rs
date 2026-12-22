//! The runtime the launcher carries: when it is packaged with one, it is
//! unpacked beside the user's data on the first start, so one exe is enough.

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bundle.rs"));
}

use std::sync::{Condvar, Mutex, OnceLock};

use crate::settings::base_dir;

static UNPACK_DONE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();

fn unpack_sync() -> &'static (Mutex<bool>, Condvar) {
    UNPACK_DONE.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

/// Unpacks the carried runtime on a background thread so the launcher window opens
/// immediately. Call [`runtime`] when starting the game to wait if still writing.
pub fn ensure_runtime_async() {
    if embedded::FILES.is_empty() {
        return;
    }
    if UNPACK_DONE.get().is_some() {
        return;
    }
    let sync = unpack_sync();
    let _ = std::thread::Builder::new()
        .name("rafx-bundle".into())
        .spawn(move || {
            ensure_runtime();
            let (lock, cv) = sync;
            if let Ok(mut done) = lock.lock() {
                *done = true;
                cv.notify_all();
            }
        });
}

/// Unpacks the carried runtime and its files when this build differs from
/// the one already unpacked (a stamp file remembers it).
pub fn ensure_runtime() {
    if embedded::FILES.is_empty() {
        return;
    }
    let dir = base_dir().join("bin-nvidia");
    let stamp_file = dir.join("runtime.stamp");
    let stamp = format!("{:016x}", embedded::STAMP);
    let model = "dlss/nvngx_dlss.dll";
    let model_ready = embedded::FILES.iter().find(|(name, _)| *name == model).is_none_or(
        |(_, bytes)| {
            dir.join(model)
                .metadata()
                .is_ok_and(|m| m.len() == bytes.len() as u64)
        },
    );
    if model_ready
        && dir.join("rafx.exe").is_file()
        && std::fs::read_to_string(&stamp_file).is_ok_and(|s| s.trim() == stamp)
    {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    let mut wrote_runtime = true;
    for (name, bytes) in embedded::FILES {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&path, bytes).is_err() {
            wrote_runtime = false;
        }
    }
    // A runtime in use cannot be replaced: the stamp waits for the next start.
    if wrote_runtime {
        let _ = std::fs::write(stamp_file, stamp);
    }
}

/// The unpacked runtime, when this launcher carries one (waits for background unpack if active).
pub fn runtime() -> Option<std::path::PathBuf> {
    if embedded::FILES.is_empty() {
        return None;
    }
    if let Some((lock, cv)) = UNPACK_DONE.get() {
        if let Ok(mut done) = lock.lock() {
            while !*done {
                done = cv.wait(done).unwrap_or_else(|e| e.into_inner());
            }
        }
    }
    let exe = base_dir().join("bin-nvidia").join("rafx.exe");
    exe.is_file().then_some(exe)
}
