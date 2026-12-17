//! The runtime the launcher carries: when it is packaged with one, it is
//! unpacked beside the user's data on the first start, so one exe is enough.

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bundle.rs"));
}

use crate::settings::base_dir;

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
    let model_ready = embedded::FILES.iter().find(|(name, _)| *name == model)
        .is_none_or(|(_, bytes)| dir.join(model).metadata().is_ok_and(|m| m.len() == bytes.len() as u64));
    if model_ready && dir.join("rafx.exe").is_file()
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

/// The unpacked runtime, when this launcher carries one.
pub fn runtime() -> Option<std::path::PathBuf> {
    if embedded::FILES.is_empty() {
        return None;
    }
    let exe = base_dir().join("bin-nvidia").join("rafx.exe");
    exe.is_file().then_some(exe)
}
