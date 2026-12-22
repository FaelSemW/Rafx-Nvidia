//! The AMD FidelityFX files the title needs for FSR, fetched from AMD's own
//! GitHub (the FidelityFX SDK) when the user asks, under AMD's licence.
//!
//! The same files and hashes as the package script this project was tested
//! with: `signedbin` of FidelityFX SDK v2.4.0. The game only loads them with
//! AMD's valid signature; each file is checked against its SHA-256.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

use crate::i18n::{tf, tr};
use crate::settings::Language;

/// Progress event sent by background dependency downloads.
pub enum DepEvent {
    Line(String),
    Done { line: String, error: bool },
}

/// The SDK version the hashes below are of.
const TAG: &str = "v2.4.0";

const BASE: &str = "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK";

/// The files the title loads, with the SHA-256 of the tested copies.
pub const FILES: [(&str, &str); 3] = [
    (
        "amd_fidelityfx_loader_dx12.dll",
        "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB",
    ),
    (
        "amd_fidelityfx_upscaler_dx12.dll",
        "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE",
    ),
    (
        "amd_fidelityfx_framegeneration_dx12.dll",
        "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6",
    ),
];

/// Where the files go: beside the unpacked runtime, where it looks for
/// `fsr\`.
pub fn fsr_dir() -> PathBuf {
    crate::settings::base_dir().join("bin").join("fsr")
}

/// Whether all three files are there.
pub fn fsr_present() -> bool {
    FILES.iter().all(|(name, _)| fsr_dir().join(name).is_file())
}

fn url(path: &str) -> String {
    format!("{BASE}/{TAG}/Kits/FidelityFX/{path}")
}

/// Fetches the missing files (and AMD's licence) in a thread of its own,
/// reporting each step on `tx`. Existing files with the right hash are kept.
pub fn download_fsr(lang: Language, tx: Sender<DepEvent>) {
    std::thread::spawn(move || {
        let dir = fsr_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            let _ = tx.send(DepEvent::Done {
                line: tf(lang, "Could not create {0}", &[&dir.display().to_string()]),
                error: true,
            });
            return;
        }
        let _ = tx.send(DepEvent::Line(tf(
            lang,
            "AMD FidelityFX SDK {0}, from github.com/GPUOpen-LibrariesAndSDKs",
            &[TAG],
        )));
        for (name, wanted) in FILES {
            let to = dir.join(name);
            if sha256(&to).as_deref() == Some(wanted) {
                let _ = tx.send(DepEvent::Line(format!(
                    "{name}: {}",
                    tr(lang, "já está lá", "already present")
                )));
                continue;
            }
            let _ = tx.send(DepEvent::Line(tf(lang, "Downloading {0}...", &[name])));
            let part = dir.join(format!("{name}.part"));
            match curl(&url(&format!("signedbin/{name}")), &part, lang) {
                Ok(()) => {}
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    let _ = tx.send(DepEvent::Done {
                        line: format!("{}: {e}", tr(lang, "Falhou", "Failed")),
                        error: true,
                    });
                    return;
                }
            }
            let got = sha256(&part).unwrap_or_default();
            if got != wanted {
                let _ = std::fs::remove_file(&part);
                let _ = tx.send(DepEvent::Done {
                    line: tf(
                        lang,
                        "{0}: downloaded file mismatch (SHA-256 {1}); discarded",
                        &[name, &got],
                    ),
                    error: true,
                });
                return;
            }
            let _ = std::fs::rename(&part, &to);
            let size = std::fs::metadata(&to).map_or(0, |m| m.len());
            let _ = tx.send(DepEvent::Line(format!(
                "{name}: {:.1} MB ok",
                size as f64 / 1_048_576.0
            )));
        }
        let licence = dir.join("amd-fidelityfx-license.md");
        if curl(&url("docs/license.md"), &licence, lang).is_ok() {
            let _ = tx.send(DepEvent::Line(format!(
                "{}: {}",
                tr(lang, "Licença da AMD", "AMD license"),
                licence.display()
            )));
        }
        let _ = tx.send(DepEvent::Done {
            line: tr(
                lang,
                "FSR pronto; é usado na próxima vez que o jogo abrir.",
                "FSR ready; used the next time the game launches.",
            )
            .to_owned(),
            error: false,
        });
    });
}

/// `curl.exe`, silently, into `to`.
fn curl(from: &str, to: &Path, lang: Language) -> Result<(), String> {
    let mut command = Command::new("curl.exe");
    command
        .args(["--location", "--fail", "--silent", "--show-error", "--output"])
        .arg(to)
        .arg(from)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let status = command
        .status()
        .map_err(|e| tf(lang, "curl.exe failed to start: {0}", &[&e.to_string()]))?;
    if status.success() {
        Ok(())
    } else {
        Err(tf(lang, "curl.exe exited with {0}", &[&status.to_string()]))
    }
}

/// The file's SHA-256, uppercase hex.
fn sha256(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).ok()?;
    let digest = Sha256::digest(&bytes);
    Some(digest.iter().map(|b| format!("{b:02X}")).collect())
}

/// The NVIDIA Streamline release the DLSS files come from.
const DLSS_TAG: &str = "v2.14.16";
const DLSS_URL: &str =
    "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip";

/// The files DLSS (SR, Ray Reconstruction) and Frame Generation load.
const DLSS_FILES: [&str; 8] = [
    "sl.interposer.dll",
    "sl.common.dll",
    "sl.dlss_g.dll",
    "sl.reflex.dll",
    "sl.pcl.dll",
    "nvngx_dlss.dll",
    "nvngx_dlssd.dll",
    "nvngx_dlssg.dll",
];

/// Verified Intel XeSS SDK release (`libxess.dll`, `libxess_fg.dll`, `libxell.dll`).
const XESS_TAG: &str = "v3.0.2";
const XESS_URL: &str =
    "https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip";
const XESS_SHA256: &str = "88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990";
const XESS_FILES: [&str; 3] = ["libxess.dll", "libxess_fg.dll", "libxell.dll"];

/// Files Streamline requires in `RAFX_STREAMLINE_DIR` (or `streamline\`) for DLSS-G and Reflex.
const STREAMLINE_FILES: [&str; 6] = [
    "sl.interposer.dll",
    "sl.common.dll",
    "sl.dlss_g.dll",
    "sl.reflex.dll",
    "sl.pcl.dll",
    "nvngx_dlssg.dll",
];

/// Where the DLSS files go: `dlss\` beside the unpacked runtime.
pub fn dlss_dir() -> PathBuf {
    crate::settings::base_dir().join("bin").join("dlss")
}

fn model_present(dir: &Path) -> bool {
    dir.join("nvngx_dlss.dll").metadata().is_ok_and(|file| file.is_file() && file.len() > 0)
}

/// Super Resolution works independently of the optional frame generation DLL.
pub fn dlss_model_dir() -> Option<PathBuf> {
    let runtime = crate::runner::rafx_exe();
    let parent = runtime.parent()?;
    std::env::var_os("RAFX_DLSS_PATH")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .into_iter()
        .chain([dlss_dir(), parent.join("dlss"), parent.to_path_buf()])
        .find(|dir| model_present(dir))
}

fn streamline_present(dir: &Path) -> bool {
    STREAMLINE_FILES
        .iter()
        .all(|name| dir.join(name).metadata().is_ok_and(|file| file.is_file() && file.len() > 0))
}

/// Directory containing Streamline's interposer and DLSS-G plugins (`RAFX_STREAMLINE_DIR`).
pub fn streamline_dir() -> Option<PathBuf> {
    let runtime = crate::runner::rafx_exe();
    let parent = runtime.parent()?;
    std::env::var_os("RAFX_STREAMLINE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .into_iter()
        .chain([parent.join("streamline"), dlss_dir(), parent.join("dlss"), parent.to_path_buf()])
        .find(|dir| streamline_present(dir))
}

pub fn dlss_present() -> bool {
    dlss_model_dir().is_some()
}

/// Default folder where users can place Intel XeSS DLLs (`libxess.dll`, `libxess_fg.dll`, `libxell.dll`).
pub fn xess_default_dir() -> PathBuf {
    crate::settings::base_dir().join("bin").join("xess")
}

fn xess_dir_valid(dir: &Path) -> bool {
    dir.join("libxess.dll")
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// Folder containing Intel XeSS (`libxess.dll`), checked in custom path, `bin\xess`, or beside `rafx.exe`.
pub fn xess_dir(custom: Option<&Path>) -> Option<PathBuf> {
    let runtime = crate::runner::rafx_exe();
    let parent = runtime.parent();
    custom
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .into_iter()
        .chain(std::env::var_os("RAFX_XESS_PATH").filter(|v| !v.is_empty()).map(PathBuf::from))
        .chain([xess_default_dir()])
        .chain(parent.into_iter().flat_map(|p| [p.join("xess"), p.to_path_buf()]))
        .find(|dir| xess_dir_valid(dir))
}

pub fn xess_present(custom: Option<&Path>) -> bool {
    xess_dir(custom).is_some()
}

pub fn xess_fg_present(custom: Option<&Path>) -> bool {
    xess_dir(custom).is_some_and(|dir| {
        dir.join("libxess_fg.dll").is_file() && dir.join("libxell.dll").is_file()
    })
}

/// Default folder where users can place DLSS INT8 (`dlssg_sm86.dll` + `dlssg_sm86\backend\sm86_backend.dll`).
pub fn dlss_int8_default_dir() -> PathBuf {
    crate::settings::base_dir().join("bin").join("dlss-int8")
}

fn dlss_int8_valid(dir: &Path) -> bool {
    dir.join("dlssg_sm86.dll").is_file()
        && dir.join("dlssg_sm86").join("backend").join("sm86_backend.dll").is_file()
}

/// Resolves a valid DLSS INT8 runtime folder for `RAFX_DLSS_INT8_DIR`.
pub fn dlss_int8_dir(custom: Option<&Path>) -> Option<PathBuf> {
    let runtime = crate::runner::rafx_exe();
    let parent = runtime.parent();
    custom
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .into_iter()
        .chain(std::env::var_os("RAFX_DLSS_INT8_DIR").filter(|v| !v.is_empty()).map(PathBuf::from))
        .chain([dlss_int8_default_dir()])
        .chain(parent.map(|p| p.join("dlss-int8")))
        .find(|dir| dlss_int8_valid(dir))
}

/// Resolves an existing external MFG Unlocker DLL path (`RAFX_MFG_UNLOCKER`).
pub fn mfg_unlocker_path(custom: Option<&Path>) -> Option<PathBuf> {
    custom
        .filter(|p| p.is_file())
        .map(Path::to_path_buf)
        .or_else(|| {
            let fallback = crate::settings::base_dir().join("bin").join("mfg-unlocker.dll");
            fallback.is_file().then_some(fallback)
        })
}

/// Fetches the DLSS files from NVIDIA's own GitHub in a thread of its own,
/// reporting each step on `tx`.
struct ZipPackage {
    dir: PathBuf,
    header: String,
    already_msg: String,
    downloading_msg: String,
    ready_msg: String,
    url: &'static str,
    zip_name: &'static str,
    zip_sha256: Option<&'static str>,
    zip_prefix: &'static str,
    wanted: &'static [&'static str],
    required: &'static str,
}

fn spawn_zip_download(pkg: ZipPackage, lang: Language, tx: Sender<DepEvent>) {
    std::thread::spawn(move || {
        if std::fs::create_dir_all(&pkg.dir).is_err() {
            let _ = tx.send(DepEvent::Done {
                line: tf(lang, "Could not create {0}", &[&pkg.dir.display().to_string()]),
                error: true,
            });
            return;
        }
        let _ = tx.send(DepEvent::Line(pkg.header));
        if pkg.wanted.iter().all(|name| pkg.dir.join(name).is_file()) {
            let _ = tx.send(DepEvent::Done {
                line: pkg.already_msg,
                error: false,
            });
            return;
        }
        let zip = std::env::temp_dir().join(pkg.zip_name);
        let _ = tx.send(DepEvent::Line(pkg.downloading_msg));
        if let Err(e) = curl(pkg.url, &zip, lang) {
            let _ = tx.send(DepEvent::Done {
                line: format!("{}: {e}", tr(lang, "Falhou", "Failed")),
                error: true,
            });
            return;
        }
        if let Some(expected) = pkg.zip_sha256 {
            let got = sha256(&zip).unwrap_or_default();
            if got != expected {
                let _ = std::fs::remove_file(&zip);
                let _ = tx.send(DepEvent::Done {
                    line: format!(
                        "{}: SHA-256 mismatch",
                        tr(lang, "Falhou", "Failed")
                    ),
                    error: true,
                });
                return;
            }
        }
        let result = extract_zip_subset(
            &zip,
            &pkg.dir,
            pkg.zip_prefix,
            pkg.wanted,
            pkg.required,
            lang,
            &tx,
        );
        let _ = std::fs::remove_file(&zip);
        match result {
            Ok(()) => {
                let _ = tx.send(DepEvent::Done {
                    line: pkg.ready_msg,
                    error: false,
                });
            }
            Err(e) => {
                let _ = tx.send(DepEvent::Done {
                    line: format!("{}: {e}", tr(lang, "Falhou", "Failed")),
                    error: true,
                });
            }
        }
    });
}

/// Fetches the DLSS and Streamline DLLs from NVIDIA's public Streamline SDK
/// release on GitHub, extracts the production x64 binaries, and removes the
/// downloaded zip.
pub fn download_dlss(lang: Language, tx: Sender<DepEvent>) {
    spawn_zip_download(
        ZipPackage {
            dir: dlss_dir(),
            header: tf(lang, "NVIDIA Streamline {0}, from github.com/NVIDIA-RTX/Streamline", &[DLSS_TAG]),
            already_msg: tr(lang, "DLSS já está lá.", "DLSS is already present.").to_owned(),
            downloading_msg: tr(
                lang,
                "Baixando o pacote da NVIDIA (pode demorar)...",
                "Downloading NVIDIA package (this may take a while)...",
            )
            .to_owned(),
            ready_msg: tr(
                lang,
                "DLSS pronto; é usado na próxima vez que o jogo abrir.",
                "DLSS ready; used the next time the game launches.",
            )
            .to_owned(),
            url: DLSS_URL,
            zip_name: "rafx-streamline.zip",
            zip_sha256: None,
            zip_prefix: "bin/x64",
            wanted: &DLSS_FILES,
            required: "nvngx_dlss.dll",
        },
        lang,
        tx,
    );
}

/// Fetches verified Intel XeSS SDK 3.0.2 (`libxess.dll`, `libxess_fg.dll`, `libxell.dll`)
/// from GitHub and installs them into `bin\xess\`.
pub fn download_xess(lang: Language, tx: Sender<DepEvent>) {
    spawn_zip_download(
        ZipPackage {
            dir: xess_default_dir(),
            header: format!("Intel XeSS SDK {XESS_TAG}, from github.com/intel/xess"),
            already_msg: tr(lang, "XeSS já está lá.", "XeSS is already present.").to_owned(),
            downloading_msg: tr(
                lang,
                "Baixando Intel XeSS v3.0.2 (~75 MB)...",
                "Downloading Intel XeSS v3.0.2 (~75 MB)...",
            )
            .to_owned(),
            ready_msg: tr(
                lang,
                "XeSS 3.0.2 pronto (SR + Frame Gen); ativo ao abrir o jogo.",
                "XeSS 3.0.2 ready (SR + Frame Gen); active next launch.",
            )
            .to_owned(),
            url: XESS_URL,
            zip_name: "rafx-xess-sdk.zip",
            zip_sha256: Some(XESS_SHA256),
            zip_prefix: "bin",
            wanted: &XESS_FILES,
            required: "libxess.dll",
        },
        lang,
        tx,
    );
}

/// Extracts only the target DLLs under `prefix/<name>` from a downloaded SDK zip.
fn extract_zip_subset(
    zip: &Path,
    dir: &Path,
    prefix: &str,
    wanted: &[&str],
    required: &str,
    lang: Language,
    tx: &Sender<DepEvent>,
) -> Result<(), String> {
    let file = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut got = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let path = entry.name().replace('\\', "/");
        let Some(name) = path.rsplit('/').next() else { continue };
        if !wanted.contains(&name) {
            continue;
        }
        if !path.eq_ignore_ascii_case(&format!("{prefix}/{name}")) {
            continue;
        }
        let to = dir.join(name);
        let tmp = dir.join(format!("{name}.new"));
        let mut out = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        drop(out);
        std::fs::rename(&tmp, &to).map_err(|e| e.to_string())?;
        got += 1;
        let _ = tx.send(DepEvent::Line(format!(
            "{name}: {:.1} MB ok",
            std::fs::metadata(&to).map_or(0, |m| m.len()) as f64 / 1_048_576.0
        )));
    }
    if got == 0 || !dir.join(required).is_file() {
        return Err(
            tr(lang, "arquivo principal ausente no pacote", "required DLL missing from package").to_owned(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::FILES;

    #[test]
    fn dlss_super_resolution_does_not_require_frame_generation() {
        let dir = std::env::temp_dir().join(format!("rafx-sr-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("nvngx_dlss.dll");
        std::fs::write(&file, []).unwrap();
        assert!(!super::model_present(&dir));
        std::fs::write(&file, b"fixture").unwrap();
        assert!(super::model_present(&dir));
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn every_file_is_named_and_hashed() {
        for (name, hash) in FILES {
            assert!(name.ends_with(".dll"), "{name}");
            assert_eq!(hash.len(), 64, "{name}");
            assert!(hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()), "{name}");
        }
    }

    #[test]
    fn dlss_and_xess_lists_match_expected_runtime_files() {
        assert!(!super::DLSS_FILES.contains(&"sl.dlss.dll"));
        assert!(super::DLSS_FILES.contains(&"nvngx_dlss.dll"));
        assert!(super::DLSS_FILES.contains(&"nvngx_dlssd.dll"));
        assert!(super::DLSS_FILES.contains(&"nvngx_dlssg.dll"));
        assert_eq!(super::XESS_FILES, ["libxess.dll", "libxess_fg.dll", "libxell.dll"]);
        assert_eq!(super::XESS_SHA256.len(), 64);
    }
}
