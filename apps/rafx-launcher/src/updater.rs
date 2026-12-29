//! GitHub auto-updater targeting `FaelSemW/Rafx-Nvidia` releases.
//! Uses Windows built-in `curl.exe` over HTTPS with strict host allowlisting,
//! optional `SHA256SUMS.txt` verification, PE header sanity checking, and
//! `.old` self-replacement.

use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::settings::base_dir;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_SLUG: &str = "FaelSemW/Rafx-Nvidia";
pub const RELEASES_API: &str = "https://api.github.com/repos/FaelSemW/Rafx-Nvidia/releases";
pub const RELEASES_PAGE: &str = "https://github.com/FaelSemW/Rafx-Nvidia/releases";
const PREFERRED_ASSET_EXE: &str = "RAFx-NVIDIA-RT-Mesh-Experimental.exe";
const CHECKSUMS_NAME: &str = "SHA256SUMS.txt";
const MAX_RELEASE_BYTES: u64 = 192 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    name: Option<String>,
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub checksums_url: Option<String>,
    pub published_at: String,
}

#[derive(Debug, Clone)]
pub enum CheckOutcome {
    NoReleasesYet,
    UpToDate {
        latest_version: String,
        #[allow(dead_code)]
        release_url: String,
    },
    Available(ReleaseInfo),
}

#[derive(Debug, Clone)]
pub enum UpdaterEvent {
    CheckDone(Result<CheckOutcome, String>),
    Progress(String),
    InstallDone {
        #[allow(dead_code)]
        relaunched_exe: PathBuf,
    },
    InstallError(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: String,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => compare_prerelease(&self.pre, &other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = compare_identifier(x, y);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

fn compare_identifier(a: &str, b: &str) -> Ordering {
    let is_num = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match (is_num(a), is_num(b)) {
        (true, true) => {
            let x = a.trim_start_matches('0');
            let y = b.trim_start_matches('0');
            x.len()
                .cmp(&y.len())
                .then_with(|| x.cmp(y))
                .then_with(|| a.cmp(b))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let stripped = stripped.split_once('+').map_or(stripped, |(v, _)| v);
    let (core, pre) = match stripped.split_once('-') {
        Some((c, p)) => (c, p.to_owned()),
        None => (stripped, String::new()),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

pub fn allowed_release_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') || authority.contains(':') {
        return false;
    }
    matches!(
        authority.to_ascii_lowercase().as_str(),
        "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
            | "uploads.github.com"
    )
}

pub fn parse_checksum(contents: &str, filename: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && (name.eq_ignore_ascii_case(filename)
                || Path::new(name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(filename)))
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn pick_asset(assets: &[GitHubAsset]) -> Option<(&GitHubAsset, Option<&GitHubAsset>)> {
    let sums = assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(CHECKSUMS_NAME));
    let asset = assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(PREFERRED_ASSET_EXE))
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.ends_with(".exe") && lower.contains("rafx")
            })
        })
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.ends_with(".zip") && (lower.contains("rafx") || lower.contains("win"))
            })
        })
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")))
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".zip")))?;
    Some((asset, sums))
}

fn evaluate_releases_json(json: &str, current_ver: &str) -> Result<CheckOutcome, String> {
    let releases: Vec<GitHubRelease> =
        serde_json::from_str(json).map_err(|e| format!("Parsing GitHub releases JSON: {e}"))?;
    let mut best: Option<(SemVer, GitHubRelease)> = None;
    for rel in releases {
        if rel.draft || rel.prerelease {
            continue;
        }
        let Some(ver) = parse_semver(&rel.tag_name) else {
            continue;
        };
        if pick_asset(&rel.assets).is_none() {
            continue;
        }
        if best.as_ref().is_none_or(|(b, _)| ver > *b) {
            best = Some((ver, rel));
        }
    }
    let Some((ver, rel)) = best else {
        return Ok(CheckOutcome::NoReleasesYet);
    };
    let (asset, sums) = pick_asset(&rel.assets).ok_or_else(|| "Missing asset".to_owned())?;
    if !allowed_release_url(&asset.browser_download_url) {
        return Err("Release asset points outside GitHub HTTPS hosts.".to_owned());
    }
    if let Some(s) = sums {
        if !allowed_release_url(&s.browser_download_url) {
            return Err("Checksums URL points outside GitHub HTTPS hosts.".to_owned());
        }
    }
    let version = if ver.pre.is_empty() {
        format!("{}.{}.{}", ver.major, ver.minor, ver.patch)
    } else {
        format!("{}.{}.{}-{}", ver.major, ver.minor, ver.patch, ver.pre)
    };
    let html_url = if rel.html_url.is_empty() {
        format!("{RELEASES_PAGE}/tag/{}", rel.tag_name)
    } else {
        rel.html_url
    };
    if !is_newer(current_ver, &version) {
        return Ok(CheckOutcome::UpToDate {
            latest_version: version,
            release_url: html_url,
        });
    }
    let name = rel
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| rel.tag_name.clone());
    Ok(CheckOutcome::Available(ReleaseInfo {
        tag: rel.tag_name,
        version,
        name,
        notes: rel.body.unwrap_or_default(),
        html_url,
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
        checksums_url: sums.map(|s| s.browser_download_url.clone()),
        published_at: rel
            .published_at
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect(),
    }))
}

fn curl_bin() -> PathBuf {
    let sys = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let path = sys.join("System32").join("curl.exe");
    if path.is_file() {
        path
    } else {
        PathBuf::from("curl.exe")
    }
}

fn fetch_text(url: &str) -> Result<String, String> {
    if !allowed_release_url(url) {
        return Err(format!("Blocked non-GitHub HTTPS URL: {url}"));
    }
    let mut cmd = Command::new(curl_bin());
    cmd.args([
        "-sS",
        "-L",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "15",
        "--max-time",
        "30",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "X-GitHub-Api-Version: 2022-11-28",
        "-A",
        &format!("Rafx-Launcher/{CURRENT_VERSION}"),
        "-w",
        "\n%{http_code}",
        url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().map_err(|e| format!("Failed to invoke curl.exe: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("GitHub request failed: {}", stderr.trim()));
    }
    let (body, code_str) = stdout
        .rsplit_once('\n')
        .unwrap_or((stdout.as_str(), ""));
    let code: u16 = code_str.trim().parse().unwrap_or(0);
    if !(200..300).contains(&code) {
        return Err(format!("GitHub returned HTTP {code}"));
    }
    Ok(body.to_owned())
}

fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    if !allowed_release_url(url) {
        return Err(format!("Blocked download URL: {url}"));
    }
    let mut cmd = Command::new(curl_bin());
    cmd.args([
        "-sS",
        "-L",
        "--fail",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "15",
        "--max-time",
        "240",
        "-A",
        &format!("Rafx-Launcher/{CURRENT_VERSION}"),
        "-o",
    ])
    .arg(dest)
    .arg(url)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().map_err(|e| format!("Failed to invoke curl.exe: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Download failed: {}", stderr.trim()));
    }
    let meta = fs::metadata(dest).map_err(|e| format!("Downloaded file missing: {e}"))?;
    if meta.len() == 0 || meta.len() > MAX_RELEASE_BYTES {
        return Err("Downloaded update has an unexpected size.".to_owned());
    }
    Ok(())
}

pub fn check_now(tx: Sender<UpdaterEvent>) {
    std::thread::Builder::new()
        .name("rafx-update-check".into())
        .spawn(move || {
            let res = fetch_text(RELEASES_API).and_then(|json| evaluate_releases_json(&json, CURRENT_VERSION));
            let _ = tx.send(UpdaterEvent::CheckDone(res));
        })
        .ok();
}

pub fn install_update(release: ReleaseInfo, tx: Sender<UpdaterEvent>) {
    std::thread::Builder::new()
        .name("rafx-update-install".into())
        .spawn(move || match install_blocking(&release, &tx) {
            Ok(exe) => {
                let _ = tx.send(UpdaterEvent::InstallDone { relaunched_exe: exe });
            }
            Err(err) => {
                let _ = tx.send(UpdaterEvent::InstallError(err));
            }
        })
        .ok();
}

fn install_blocking(release: &ReleaseInfo, tx: &Sender<UpdaterEvent>) -> Result<PathBuf, String> {
    let expected_sha = if let Some(url) = &release.checksums_url {
        let _ = tx.send(UpdaterEvent::Progress("Verifying checksums...".to_owned()));
        let text = fetch_text(url)?;
        parse_checksum(&text, &release.asset_name)
    } else {
        None
    };

    let updates_dir = base_dir().join("updates");
    fs::create_dir_all(&updates_dir).map_err(|e| format!("Creating updates folder: {e}"))?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let temp_download = updates_dir.join(format!("download-{nonce}.tmp"));
    let _ = fs::remove_file(&temp_download);

    let _ = tx.send(UpdaterEvent::Progress(format!("Downloading {}...", release.asset_name)));
    download_file(&release.asset_url, &temp_download)?;

    let raw_bytes = fs::read(&temp_download).map_err(|e| format!("Reading downloaded update: {e}"))?;
    let _ = fs::remove_file(&temp_download);

    if let Some(expected) = expected_sha {
        let mut hasher = Sha256::new();
        hasher.update(&raw_bytes);
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(&expected) {
            return Err(format!(
                "SHA-256 mismatch for {}: expected {expected}, got {actual}",
                release.asset_name
            ));
        }
    }

    let _ = tx.send(UpdaterEvent::Progress("Preparing launcher executable...".to_owned()));
    let new_exe_bytes = if release.asset_name.to_ascii_lowercase().ends_with(".zip") {
        extract_launcher_from_zip(&raw_bytes)?
    } else {
        raw_bytes
    };

    if !new_exe_bytes.starts_with(b"MZ") || new_exe_bytes.len() > MAX_RELEASE_BYTES as usize {
        return Err("Update payload is not a valid Windows executable.".to_owned());
    }

    let current_exe = std::env::current_exe().map_err(|e| format!("Locating current executable: {e}"))?;
    let old_exe = append_suffix(&current_exe, ".old");
    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }

    let staged_exe = append_suffix(&current_exe, ".new");
    fs::write(&staged_exe, &new_exe_bytes).map_err(|e| {
        format!(
            "Cannot write update beside launcher ({e}). Try moving Rafx to a writable folder."
        )
    })?;

    if let Err(err) = fs::rename(&current_exe, &old_exe) {
        let _ = fs::remove_file(&staged_exe);
        return Err(format!("Cannot replace running executable: {err}"));
    }

    if let Err(err) = fs::rename(&staged_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        let _ = fs::remove_file(&staged_exe);
        return Err(format!("Could not finalize executable swap: {err}"));
    }

    let _ = Command::new(&current_exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    Ok(current_exe)
}

fn extract_launcher_from_zip(zip_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let reader = io::Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("Opening release ZIP: {e}"))?;
    let mut best_index = None;
    let mut best_score = 0u8;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| format!("Reading ZIP entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_ascii_lowercase();
        let file = Path::new(&name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let score = if file == PREFERRED_ASSET_EXE.to_ascii_lowercase() {
            4
        } else if file == "rafx-launcher.exe" {
            3
        } else if file.ends_with(".exe") && file.contains("rafx") && file != "rafx.exe" {
            2
        } else if file.ends_with(".exe") && file != "rafx.exe" {
            1
        } else {
            0
        };
        if score > best_score {
            best_score = score;
            best_index = Some(i);
        }
    }
    let idx = best_index.ok_or_else(|| "Release ZIP does not contain the launcher executable.".to_owned())?;
    let mut file = archive.by_index(idx).map_err(|e| format!("Extracting executable: {e}"))?;
    if file.size() > MAX_RELEASE_BYTES {
        return Err("Extracted executable exceeds size limit.".to_owned());
    }
    let mut out = Vec::with_capacity(file.size() as usize);
    file.by_ref()
        .take(MAX_RELEASE_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("Reading executable from ZIP: {e}"))?;
    Ok(out)
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

/// Removes a leftover `<launcher>.exe.old` left behind by a prior self-update.
pub fn cleanup_old_launcher() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = append_suffix(&exe, ".old");
    let Ok(meta) = fs::symlink_metadata(&old) else {
        return;
    };
    if !meta.is_file() || meta.len() > MAX_RELEASE_BYTES {
        return;
    }
    if let Ok(mut file) = File::open(&old) {
        let mut magic = [0u8; 2];
        if file.read_exact(&mut magic).is_ok() && &magic == b"MZ" {
            let _ = fs::remove_file(&old);
        }
    }
}

use std::io;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_prereleases_and_patch_bumps() {
        assert!(is_newer("1.2.4", "v1.2.5"));
        assert!(is_newer("1.2.4", "1.3.0"));
        assert!(!is_newer("1.2.4", "v1.2.4"));
        assert!(!is_newer("1.2.4", "v1.2.3"));
        assert!(is_newer("1.3.0-beta.2", "1.3.0-beta.10"));
        assert!(is_newer("1.3.0-rc.1", "1.3.0"));
    }

    #[test]
    fn empty_releases_list_returns_no_releases_yet() {
        assert!(matches!(
            evaluate_releases_json("[]", "1.2.4").unwrap(),
            CheckOutcome::NoReleasesYet
        ));
    }

    #[test]
    fn selects_portable_exe_and_checks_sha256_entries() {
        let json = r#"[
          {
            "tag_name": "v1.2.5",
            "draft": false,
            "prerelease": false,
            "name": "Rafx v1.2.5",
            "body": "Notes here",
            "html_url": "https://github.com/FaelSemW/Rafx-Nvidia/releases/tag/v1.2.5",
            "published_at": "2026-12-22T01:00:00Z",
            "assets": [
              {
                "name": "RAFx-NVIDIA-RT-Mesh-Experimental.exe",
                "browser_download_url": "https://github.com/FaelSemW/Rafx-Nvidia/releases/download/v1.2.5/RAFx-NVIDIA-RT-Mesh-Experimental.exe",
                "size": 64000000
              },
              {
                "name": "SHA256SUMS.txt",
                "browser_download_url": "https://github.com/FaelSemW/Rafx-Nvidia/releases/download/v1.2.5/SHA256SUMS.txt",
                "size": 120
              }
            ]
          }
        ]"#;
        let out = evaluate_releases_json(json, "1.2.4").unwrap();
        match out {
            CheckOutcome::Available(info) => {
                assert_eq!(info.version, "1.2.5");
                assert_eq!(info.asset_name, "RAFx-NVIDIA-RT-Mesh-Experimental.exe");
                assert!(info.checksums_url.is_some());
            }
            other => panic!("expected Available, got {other:?}"),
        }

        let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa *RAFx-NVIDIA-RT-Mesh-Experimental.exe\n";
        assert_eq!(
            parse_checksum(sums, "RAFx-NVIDIA-RT-Mesh-Experimental.exe").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
    }

    #[test]
    fn rejects_untrusted_release_hosts() {
        assert!(allowed_release_url("https://api.github.com/repos/FaelSemW/Rafx-Nvidia/releases"));
        assert!(allowed_release_url("https://objects.githubusercontent.com/foo/bar"));
        assert!(!allowed_release_url("http://github.com/foo/bar"));
        assert!(!allowed_release_url("https://evil.example.com/payload.exe"));
        assert!(!allowed_release_url("https://user@github.com/foo"));
    }

    #[test]
    fn prerelease_tag_avoids_self_update_loop() {
        let json = r#"[
          {
            "tag_name": "v1.2.7-b",
            "draft": false,
            "prerelease": false,
            "name": "RAFx NVIDIA v1.2.7b Patch",
            "body": "Hotfix rollback",
            "html_url": "https://github.com/FaelSemW/Rafx-Nvidia/releases/tag/v1.2.7-b",
            "published_at": "2026-12-29T06:30:00Z",
            "assets": [
              {
                "name": "RAFx-NVIDIA-RT-Mesh-Experimental.exe",
                "browser_download_url": "https://github.com/FaelSemW/Rafx-Nvidia/releases/download/v1.2.7-b/RAFx-NVIDIA-RT-Mesh-Experimental.exe",
                "size": 65000000
              }
            ]
          }
        ]"#;
        assert!(matches!(
            evaluate_releases_json(json, "1.2.7-b").unwrap(),
            CheckOutcome::UpToDate { latest_version, .. } if latest_version == "1.2.7-b"
        ));
        assert!(matches!(
            evaluate_releases_json(json, "1.2.6").unwrap(),
            CheckOutcome::Available(info) if info.version == "1.2.7-b"
        ));
    }
}
