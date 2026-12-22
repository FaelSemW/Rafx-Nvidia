//! Save importer, validator, automatic backup, and 1-click restore matching
//! `rafx-hle`'s `xgamesave` storage layout (`<data>/<TITLE_ID>/saves`).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::settings::{self, base_dir};

pub const DEFAULT_TITLE_ID: &str = "7952987A";
const BACKUP_PREFIX: &str = "saves-backup-";
const BACKUP_META_FILE: &str = ".rafx-backup.json";
const MANIFEST: &str = "manifest";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SlotKey {
    pub profile: String,
    pub scid: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct SlotInfo {
    pub key: SlotKey,
    pub root: PathBuf,
    pub newest_unix: Option<u64>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SaveInventory {
    pub slots: BTreeMap<SlotKey, SlotInfo>,
    pub containers: usize,
    pub newest_unix: Option<u64>,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DiscoveredSource {
    pub label: String,
    pub display_path: PathBuf,
    pub saves_dir: PathBuf,
    pub story_slots: usize,
    pub total_containers: usize,
    pub newest_unix: Option<u64>,
    pub slot_labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMeta {
    pub created_unix: u64,
    pub reason: String,
    pub story_slots: usize,
}

#[derive(Debug, Clone)]
pub struct BackupEntry {
    pub dir_name: String,
    #[allow(dead_code)]
    pub path: PathBuf,
    pub created_unix: u64,
    pub reason: String,
    pub story_slots: usize,
}

#[derive(Debug, Clone)]
pub struct CurrentSavesState {
    pub title_id: String,
    #[allow(dead_code)]
    pub title_dir: PathBuf,
    pub saves_dir: PathBuf,
    pub story_slots: usize,
    pub total_containers: usize,
    pub newest_unix: Option<u64>,
    pub slot_labels: Vec<String>,
    pub backups: Vec<BackupEntry>,
}

#[derive(Debug, Clone)]
pub struct ImportPreview {
    pub source_label: String,
    pub saves_dir: PathBuf,
    pub incoming_slots: usize,
    pub incoming_containers: usize,
    pub incoming_newest: Option<u64>,
    pub current_newest: Option<u64>,
    pub older_than_current: bool,
    pub replaced_slots: Vec<String>,
    pub preserved_slots: usize,
    pub slot_labels: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImportOutcome {
    pub slots: usize,
    #[allow(dead_code)]
    pub files: u64,
    pub backup_dir: Option<String>,
}

fn is_linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_linked(&m))
}

fn data_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !is_linked(&m) && m.len() > 0)
}

fn modified_unix(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

fn decode_legacy(file: &str) -> Option<String> {
    if file.contains('.') {
        return None;
    }
    let mut out = Vec::new();
    let mut bytes = file.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

fn encode_legacy(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn container_dir(root: &Path, name: &str) -> PathBuf {
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    let mut readable = encode_legacy(name);
    readable.truncate(100);
    root.join(format!("{readable}~{hash:016x}"))
}

fn version_number(name: &str) -> Option<u64> {
    let digits = name.strip_prefix('v')?;
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

#[derive(Debug)]
struct ParsedManifest {
    name: String,
    display: String,
    blobs: Vec<String>,
}

fn parse_manifest(bytes: &[u8]) -> Option<ParsedManifest> {
    let mut items = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (len, tail) = rest.split_first_chunk::<4>()?;
        let len = u32::from_le_bytes(*len) as usize;
        items.push(String::from_utf8(tail.get(..len)?.to_vec()).ok()?);
        rest = &tail[len..];
    }
    if items.len() < 2 {
        return None;
    }
    let blobs = items.split_off(2);
    let Ok([name, display]) = <[String; 2]>::try_from(items) else {
        return None;
    };
    Some(ParsedManifest { name, display, blobs })
}

fn read_complete_version(dir: &Path) -> io::Result<Option<(PathBuf, ParsedManifest)>> {
    let mut committed = Vec::new();
    let mut highest = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let fname = entry.file_name();
        let name = fname.to_string_lossy();
        if let Some(n) = version_number(&name) {
            highest = highest.max(n);
            if entry.file_type()?.is_dir() {
                committed.push((n, entry.path()));
            }
        }
    }
    if highest == 0 {
        return Ok(None);
    }
    committed.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    for (_, ver_dir) in committed {
        let manifest_path = ver_dir.join(MANIFEST);
        let bytes = match fs::read(&manifest_path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let Some(manifest) = parse_manifest(&bytes) else {
            continue;
        };
        let complete = (0..manifest.blobs.len()).try_fold(true, |ok, idx| -> io::Result<bool> {
            match fs::metadata(ver_dir.join(idx.to_string())) {
                Ok(m) => Ok(ok && m.is_file()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(e) => Err(e),
            }
        })?;
        if complete {
            return Ok(Some((ver_dir, manifest)));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "No complete committed save version found",
    ))
}

fn is_versioned_container_name(dir_name: &str) -> Option<&str> {
    let (prefix, hash) = dir_name.rsplit_once('~')?;
    (hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(prefix)
}

fn inspect_container_slot(
    entry: &fs::DirEntry,
    profile: &str,
    scid: &str,
) -> Option<(SlotInfo, bool)> {
    let fname = entry.file_name();
    let dir_name = fname.to_str()?;
    if dir_name.ends_with(".gone") || !plain_dir(&entry.path()) {
        return None;
    }

    if is_versioned_container_name(dir_name).is_some() {
        let (ver_dir, manifest) = read_complete_version(&entry.path()).ok()??;
        let is_story = manifest.name.starts_with("SARC")
            && !manifest.blobs.is_empty()
            && data_file(&ver_dir.join("0"));
        let newest_unix = modified_unix(&ver_dir.join(MANIFEST));
        let label = (!manifest.display.trim().is_empty()).then_some(manifest.display);
        return Some((
            SlotInfo {
                key: SlotKey {
                    profile: profile.to_owned(),
                    scid: scid.to_owned(),
                    name: manifest.name,
                },
                root: entry.path(),
                newest_unix,
                label,
            },
            is_story,
        ));
    }

    if dir_name.contains('.') {
        return None;
    }
    let decoded = decode_legacy(dir_name)?;
    let parent = entry.path().parent()?.to_path_buf();
    let versioned = container_dir(&parent, &decoded);
    if plain_dir(&versioned) {
        if let Ok(entries) = fs::read_dir(&versioned) {
            for child in entries.flatten() {
                if child
                    .file_name()
                    .to_str()
                    .and_then(version_number)
                    .is_some()
                {
                    return None;
                }
            }
        }
    }

    let mut newest = None;
    let mut has_data = false;
    for child in fs::read_dir(entry.path()).ok()?.flatten() {
        let cname = child.file_name();
        let Some(cname) = cname.to_str() else { continue };
        if cname == ".display" {
            continue;
        }
        if decode_legacy(cname).is_some() && data_file(&child.path()) {
            has_data = true;
            if let Some(m) = modified_unix(&child.path()) {
                newest = Some(newest.map_or(m, |cur: u64| cur.max(m)));
            }
        }
    }
    let display = fs::read_to_string(entry.path().join(".display"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let is_story = decoded.starts_with("SARC") && has_data;
    Some((
        SlotInfo {
            key: SlotKey {
                profile: profile.to_owned(),
                scid: scid.to_owned(),
                name: decoded,
            },
            root: entry.path(),
            newest_unix: newest,
            label: display,
        },
        is_story,
    ))
}

pub fn scan_saves(saves_dir: &Path) -> SaveInventory {
    let mut inv = SaveInventory::default();
    if !plain_dir(saves_dir) {
        return inv;
    }
    for profile_ent in fs::read_dir(saves_dir).into_iter().flatten().flatten() {
        if !plain_dir(&profile_ent.path()) {
            continue;
        }
        let profile = profile_ent.file_name().to_string_lossy().into_owned();
        for scid_ent in fs::read_dir(profile_ent.path()).into_iter().flatten().flatten() {
            if !plain_dir(&scid_ent.path()) {
                continue;
            }
            let scid = scid_ent.file_name().to_string_lossy().into_owned();
            for cont_ent in fs::read_dir(scid_ent.path()).into_iter().flatten().flatten() {
                let Some((slot, is_story)) = inspect_container_slot(&cont_ent, &profile, &scid) else {
                    continue;
                };
                inv.containers += 1;
                if is_story {
                    if slot.newest_unix > inv.newest_unix {
                        inv.newest_unix = slot.newest_unix;
                    }
                    if let Some(label) = &slot.label {
                        if !inv.labels.contains(label) {
                            inv.labels.push(label.clone());
                        }
                    }
                    inv.slots.insert(slot.key.clone(), slot);
                }
            }
        }
    }
    inv
}

/// Accepts `<port>`, `<port>/data`, `<port>/data/<title>`, `<port>/<title>`, or
/// `.../saves` directly, resolving to the regular `saves` directory.
pub fn resolve_saves_dir(picked: &Path, title_id: &str) -> Result<PathBuf, String> {
    let candidates = [
        picked.join("data").join(title_id).join("saves"),
        picked.join("data").join(DEFAULT_TITLE_ID).join("saves"),
        picked.join(title_id).join("saves"),
        picked.join(DEFAULT_TITLE_ID).join("saves"),
        picked.join("saves"),
        picked.to_path_buf(),
    ];
    for cand in &candidates {
        if plain_dir(cand) {
            let inv = scan_saves(cand);
            if !inv.slots.is_empty() || inv.containers > 0 {
                return Ok(cand.clone());
            }
        }
    }
    Err(format!("No story saves found in {}", picked.display()))
}

pub fn active_title_dir(title_id: &str) -> PathBuf {
    base_dir().join("data").join(title_id)
}

pub fn active_saves_dir(title_id: &str) -> PathBuf {
    active_title_dir(title_id).join("saves")
}

pub fn empty_state(game_exe: Option<&Path>) -> CurrentSavesState {
    let title_id = settings::title_id_hex(game_exe);
    let title_dir = active_title_dir(&title_id);
    let saves_dir = title_dir.join("saves");
    CurrentSavesState {
        title_id,
        title_dir,
        saves_dir,
        story_slots: 0,
        total_containers: 0,
        newest_unix: None,
        slot_labels: Vec::new(),
        backups: Vec::new(),
    }
}

pub fn read_current_state(game_exe: Option<&Path>) -> CurrentSavesState {
    let title_id = settings::title_id_hex(game_exe);
    read_current_state_in(&base_dir(), &title_id)
}

pub fn read_current_state_in(data_root: &Path, title_id: &str) -> CurrentSavesState {
    let title_dir = data_root.join("data").join(title_id);
    let saves_dir = title_dir.join("saves");
    let inv = scan_saves(&saves_dir);
    let backups = list_backups(&title_dir);
    CurrentSavesState {
        title_id: title_id.to_owned(),
        title_dir,
        saves_dir,
        story_slots: inv.slots.len(),
        total_containers: inv.containers,
        newest_unix: inv.newest_unix,
        slot_labels: inv.labels,
        backups,
    }
}

pub fn list_backups(title_dir: &Path) -> Vec<BackupEntry> {
    let mut out = Vec::new();
    for ent in fs::read_dir(title_dir).into_iter().flatten().flatten() {
        let fname = ent.file_name();
        let Some(name) = fname.to_str() else { continue };
        if !name.starts_with(BACKUP_PREFIX) || !plain_dir(&ent.path()) {
            continue;
        }
        let meta_path = ent.path().join(BACKUP_META_FILE);
        let meta = fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str::<BackupMeta>(&s).ok());
        let inv = scan_saves(&ent.path());
        let created_unix = meta
            .as_ref()
            .map(|m| m.created_unix)
            .or_else(|| modified_unix(&ent.path()))
            .unwrap_or(0);
        let reason = meta
            .as_ref()
            .map(|m| m.reason.clone())
            .unwrap_or_else(|| "Automatic backup".to_owned());
        out.push(BackupEntry {
            dir_name: name.to_owned(),
            path: ent.path(),
            created_unix,
            reason,
            story_slots: meta.map_or(inv.slots.len(), |m| m.story_slots.max(inv.slots.len())),
        });
    }
    out.sort_by(|a, b| b.created_unix.cmp(&a.created_unix).then_with(|| b.dir_name.cmp(&a.dir_name)));
    out
}

fn resolve_discovered_saves_dir(root: &Path, title_id: &str) -> Option<PathBuf> {
    let candidates = [
        root.join("data").join(title_id).join("saves"),
        root.join("data").join(DEFAULT_TITLE_ID).join("saves"),
        root.join(title_id).join("saves"),
        root.join(DEFAULT_TITLE_ID).join("saves"),
        root.join("saves"),
    ];
    for cand in &candidates {
        if plain_dir(cand) {
            let inv = scan_saves(cand);
            if !inv.slots.is_empty() || inv.containers > 0 {
                return Some(cand.clone());
            }
        }
    }
    None
}

pub fn discover_sources(title_id: &str) -> Vec<DiscoveredSource> {
    let active_canonical = fs::canonicalize(active_saves_dir(title_id)).ok();
    let mut seen_paths = Vec::<PathBuf>::new();
    let mut roots = Vec::<(String, PathBuf)>::new();

    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let known = [
            "RafxVictory",
            "VODKA",
            "vodka",
            "Darner",
            "larp",
            "victory",
            "PortGellhorn",
            "port-gellhorn",
        ];
        for name in known {
            let dir = local.join(name);
            if plain_dir(&dir) {
                roots.push((name.to_owned(), dir));
            }
        }
        for ent in fs::read_dir(&local).into_iter().flatten().flatten() {
            let path = ent.path();
            if !plain_dir(&path) {
                continue;
            }
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case("RafxNvidiaBenchmark") {
                continue;
            }
            if !roots.iter().any(|(_, p)| *p == path) {
                roots.push((name, path));
            }
        }
    }

    let mut found = Vec::new();
    for (label, root) in roots {
        let Some(saves_dir) = resolve_discovered_saves_dir(&root, title_id) else {
            continue;
        };
        let Ok(canonical) = fs::canonicalize(&saves_dir) else {
            continue;
        };
        if active_canonical.as_ref().is_some_and(|a| a == &canonical) {
            continue;
        }
        if seen_paths.contains(&canonical) {
            continue;
        }
        seen_paths.push(canonical);
        let inv = scan_saves(&saves_dir);
        if inv.slots.is_empty() {
            continue;
        }
        found.push(DiscoveredSource {
            label,
            display_path: root,
            saves_dir,
            story_slots: inv.slots.len(),
            total_containers: inv.containers,
            newest_unix: inv.newest_unix,
            slot_labels: inv.labels,
        });
    }
    found.sort_by(|a, b| b.newest_unix.cmp(&a.newest_unix).then_with(|| a.label.cmp(&b.label)));
    found
}

fn check_separate_source(source: &Path, active_saves: &Path) -> Result<PathBuf, String> {
    if !plain_dir(source) {
        return Err(format!("Source saves folder is invalid: {}", source.display()));
    }
    let from = fs::canonicalize(source).map_err(|e| format!("Cannot inspect {}: {e}", source.display()))?;
    let mut active_parent = active_saves;
    while !active_parent.exists() {
        let Some(p) = active_parent.parent() else {
            break;
        };
        active_parent = p;
    }
    if let Ok(resolved_active) = fs::canonicalize(active_parent) {
        if resolved_active.starts_with(&from)
            || (active_parent == active_saves && (from.starts_with(&resolved_active) || from == resolved_active))
        {
            return Err("Choose a save folder separate from the active Rafx saves.".to_owned());
        }
    }
    Ok(from)
}

pub fn preview_import(
    source_saves: &Path,
    source_label: &str,
    data_root: &Path,
    title_id: &str,
) -> Result<ImportPreview, String> {
    let active_saves = data_root.join("data").join(title_id).join("saves");
    let from = check_separate_source(source_saves, &active_saves)?;
    let incoming = scan_saves(&from);
    if incoming.slots.is_empty() {
        return Err(format!("No story saves found in {}", source_saves.display()));
    }
    let current = scan_saves(&active_saves);
    let replaced_slots: Vec<String> = incoming
        .slots
        .keys()
        .filter(|k| current.slots.contains_key(*k))
        .map(|k| k.name.clone())
        .collect();
    let preserved_slots = current
        .slots
        .keys()
        .filter(|k| !incoming.slots.contains_key(*k))
        .count();
    let older_than_current = matches!(
        (incoming.newest_unix, current.newest_unix),
        (Some(inc), Some(cur)) if inc < cur
    );
    Ok(ImportPreview {
        source_label: source_label.to_owned(),
        saves_dir: source_saves.to_path_buf(),
        incoming_slots: incoming.slots.len(),
        incoming_containers: incoming.containers,
        incoming_newest: incoming.newest_unix,
        current_newest: current.newest_unix,
        older_than_current,
        replaced_slots,
        preserved_slots,
        slot_labels: incoming.labels,
    })
}

struct StagingGuard(PathBuf);

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn copy_tree_plain(from: &Path, to: &Path, skip_dir_names: &[&str]) -> Result<u64, String> {
    let mut stack = vec![(from.to_path_buf(), to.to_path_buf())];
    let mut copied_files = 0u64;
    while let Some((src_dir, dst_dir)) = stack.pop() {
        fs::create_dir_all(&dst_dir).map_err(|e| format!("Creating {}: {e}", dst_dir.display()))?;
        let entries = fs::read_dir(&src_dir).map_err(|e| format!("Reading {}: {e}", src_dir.display()))?;
        for ent in entries {
            let ent = ent.map_err(|e| format!("Reading entry in {}: {e}", src_dir.display()))?;
            let fname = ent.file_name();
            let name = fname.to_string_lossy();
            if name == BACKUP_META_FILE || name.starts_with(".staging-") {
                continue;
            }
            if skip_dir_names.iter().any(|s| *s == name) {
                continue;
            }
            let meta = ent.metadata().map_err(|e| format!("Inspecting {}: {e}", ent.path().display()))?;
            if is_linked(&meta) {
                return Err(format!("Skipped linked file/directory: {}", ent.path().display()));
            }
            let dest = dst_dir.join(&fname);
            if meta.is_dir() {
                stack.push((ent.path(), dest));
            } else if meta.is_file() {
                let mut input = fs::File::open(ent.path())
                    .map_err(|e| format!("Opening {}: {e}", ent.path().display()))?;
                let mut buf = Vec::with_capacity(meta.len() as usize);
                input
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("Reading {}: {e}", ent.path().display()))?;
                let mut out = fs::File::create_new(&dest)
                    .map_err(|e| format!("Creating {}: {e}", dest.display()))?;
                out.write_all(&buf)
                    .map_err(|e| format!("Writing {}: {e}", dest.display()))?;
                out.sync_all().ok();
                if let Ok(mtime) = meta.modified() {
                    let _ = out.set_modified(mtime);
                }
                copied_files += 1;
            }
        }
    }
    Ok(copied_files)
}

fn validate_staged_saves(saves: &Path) -> Result<(), String> {
    let mut bad = Vec::new();
    for profile_ent in fs::read_dir(saves).map_err(|e| format!("Validating saves: {e}"))? {
        let profile_ent = profile_ent.map_err(|e| format!("Validating saves: {e}"))?;
        if !profile_ent.file_type().map_err(|e| format!("{e}"))?.is_dir() {
            continue;
        }
        for scid_ent in fs::read_dir(profile_ent.path()).map_err(|e| format!("Validating saves: {e}"))? {
            let scid_ent = scid_ent.map_err(|e| format!("Validating saves: {e}"))?;
            if !scid_ent.file_type().map_err(|e| format!("{e}"))?.is_dir() {
                continue;
            }
            for cont in fs::read_dir(scid_ent.path()).map_err(|e| format!("Validating saves: {e}"))? {
                let cont = cont.map_err(|e| format!("Validating saves: {e}"))?;
                let name = cont.file_name().to_string_lossy().into_owned();
                if let Some(prefix) = is_versioned_container_name(&name) {
                    if cont.file_type().map_err(|e| format!("{e}"))?.is_dir() {
                        if read_complete_version(&cont.path()).is_err() {
                            bad.push(prefix.to_owned());
                        }
                    } else {
                        bad.push(prefix.to_owned());
                    }
                }
            }
        }
    }
    if !bad.is_empty() {
        bad.sort();
        bad.dedup();
        return Err(format!("Corrupt or incomplete save containers: {}", bad.join(", ")));
    }
    Ok(())
}

fn next_backup_dir(title_dir: &Path, now: u64) -> PathBuf {
    let base = title_dir.join(format!("{BACKUP_PREFIX}{now}"));
    if !base.exists() {
        return base;
    }
    for seq in 1..=999 {
        let cand = title_dir.join(format!("{BACKUP_PREFIX}{now}-{seq}"));
        if !cand.exists() {
            return cand;
        }
    }
    title_dir.join(format!("{BACKUP_PREFIX}{now}-{}", std::process::id()))
}

fn write_backup_meta(backup_dir: &Path, created_unix: u64, reason: &str, story_slots: usize) {
    let meta = BackupMeta {
        created_unix,
        reason: reason.to_owned(),
        story_slots,
    };
    if let Ok(json) = serde_json::to_string_pretty(&meta) {
        let _ = fs::write(backup_dir.join(BACKUP_META_FILE), json);
    }
}

fn swap_staged_with_backup(
    staged: &Path,
    active_saves: &Path,
    title_dir: &Path,
    reason: &str,
) -> Result<Option<String>, String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let backup_dir = if active_saves.exists() {
        let cur_inv = scan_saves(active_saves);
        let backup = next_backup_dir(title_dir, now);
        fs::rename(active_saves, &backup)
            .map_err(|e| format!("Could not back up current saves ({e}). Close the game before importing saves."))?;
        write_backup_meta(&backup, now, reason, cur_inv.slots.len());
        Some(backup)
    } else {
        None
    };

    if let Err(err) = fs::rename(staged, active_saves) {
        if let Some(backup) = &backup_dir {
            let _ = fs::rename(backup, active_saves);
        }
        return Err(format!("Could not install saves at {}: {err}", active_saves.display()));
    }
    Ok(backup_dir
        .and_then(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_owned)))
}

pub fn create_manual_backup(data_root: &Path, title_id: &str) -> Result<BackupEntry, String> {
    let title_dir = data_root.join("data").join(title_id);
    let active_saves = title_dir.join("saves");
    if !plain_dir(&active_saves) {
        return Err("No active saves folder to back up.".to_owned());
    }
    let inv = scan_saves(&active_saves);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let backup_dir = next_backup_dir(&title_dir, now);
    copy_tree_plain(&active_saves, &backup_dir, &[])?;
    let reason = "Manual backup".to_owned();
    write_backup_meta(&backup_dir, now, &reason, inv.slots.len());
    Ok(BackupEntry {
        dir_name: backup_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned(),
        path: backup_dir,
        created_unix: now,
        reason,
        story_slots: inv.slots.len(),
    })
}

pub fn import_saves(
    source_saves: &Path,
    source_label: &str,
    data_root: &Path,
    title_id: &str,
    keep_other_slots: bool,
) -> Result<ImportOutcome, String> {
    let title_dir = data_root.join("data").join(title_id);
    let active_saves = title_dir.join("saves");
    let from = check_separate_source(source_saves, &active_saves)?;
    fs::create_dir_all(&title_dir).map_err(|e| format!("Creating {}: {e}", title_dir.display()))?;

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let staging_root = title_dir.join(format!(".staging-{}-{nonce}", std::process::id()));
    let _guard = StagingGuard(staging_root.clone());
    let staged_saves = staging_root.join("saves");
    let mut files = copy_tree_plain(&from, &staged_saves, &[])?;
    validate_staged_saves(&staged_saves)?;
    let incoming = scan_saves(&staged_saves);
    if incoming.slots.is_empty() {
        return Err(format!("No story saves found in {}", source_saves.display()));
    }

    if keep_other_slots && plain_dir(&active_saves) {
        let current = scan_saves(&active_saves);
        for (key, slot) in &current.slots {
            if incoming.slots.contains_key(key) {
                continue;
            }
            if let Ok(rel) = slot.root.strip_prefix(&active_saves) {
                let dest = staged_saves.join(rel);
                files += copy_tree_plain(&slot.root, &dest, &[])?;
            }
        }
        validate_staged_saves(&staged_saves)?;
    }

    let merged = scan_saves(&staged_saves);
    let reason = format!("Before import from {source_label}");
    let backup_dir = swap_staged_with_backup(&staged_saves, &active_saves, &title_dir, &reason)?;
    Ok(ImportOutcome {
        slots: merged.slots.len(),
        files,
        backup_dir,
    })
}

pub fn restore_backup(
    backup_dir_name: &str,
    data_root: &Path,
    title_id: &str,
) -> Result<ImportOutcome, String> {
    if !backup_dir_name.starts_with(BACKUP_PREFIX) || backup_dir_name.contains(['/', '\\']) {
        return Err("Invalid backup identifier.".to_owned());
    }
    let title_dir = data_root.join("data").join(title_id);
    let backup_path = title_dir.join(backup_dir_name);
    if !plain_dir(&backup_path) {
        return Err(format!("Backup not found: {backup_dir_name}"));
    }
    let active_saves = title_dir.join("saves");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let staging_root = title_dir.join(format!(".staging-restore-{}-{nonce}", std::process::id()));
    let _guard = StagingGuard(staging_root.clone());
    let staged_saves = staging_root.join("saves");
    let files = copy_tree_plain(&backup_path, &staged_saves, &[])?;
    validate_staged_saves(&staged_saves)?;
    let restored = scan_saves(&staged_saves);
    let backup_dir = swap_staged_with_backup(
        &staged_saves,
        &active_saves,
        &title_dir,
        &format!("Before restore of {backup_dir_name}"),
    )?;
    Ok(ImportOutcome {
        slots: restored.slots.len(),
        files,
        backup_dir,
    })
}

pub fn delete_backup(backup_dir_name: &str, data_root: &Path, title_id: &str) -> Result<(), String> {
    if !backup_dir_name.starts_with(BACKUP_PREFIX) || backup_dir_name.contains(['/', '\\']) {
        return Err("Invalid backup identifier.".to_owned());
    }
    let target = data_root.join("data").join(title_id).join(backup_dir_name);
    if plain_dir(&target) {
        fs::remove_dir_all(&target).map_err(|e| format!("Could not delete {backup_dir_name}: {e}"))?;
    }
    Ok(())
}

pub fn format_unix_time(secs: u64) -> String {
    if secs == 0 {
        return "-".to_owned();
    }
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    // Howard Hinnant civil-from-days algorithm (UTC).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{min:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("rafx-saves-{tag}-{}-{unique}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_versioned_slot(saves_dir: &Path, slot_name: &str, display: &str, payload: &[u8]) {
        let scid = saves_dir.join("0009000000000001").join("default");
        let cont = container_dir(&scid, slot_name).join("v1");
        fs::create_dir_all(&cont).unwrap();
        let mut manifest = Vec::new();
        for s in [slot_name, display, "save"] {
            manifest.extend_from_slice(&(s.len() as u32).to_le_bytes());
            manifest.extend_from_slice(s.as_bytes());
        }
        fs::write(cont.join(MANIFEST), manifest).unwrap();
        fs::write(cont.join("0"), payload).unwrap();
    }

    #[test]
    fn resolves_all_port_folder_shapes_and_scans_versioned_slots() {
        let root = temp_test_dir("resolve");
        let saves = root.join("data").join(DEFAULT_TITLE_ID).join("saves");
        write_versioned_slot(&saves, "SARC0001", "Slot 1 - Beach", b"story1");
        write_versioned_slot(&saves, "Player", "Profile", b"prefs");

        assert_eq!(resolve_saves_dir(&root, DEFAULT_TITLE_ID).unwrap(), saves);
        assert_eq!(
            resolve_saves_dir(&root.join("data"), DEFAULT_TITLE_ID).unwrap(),
            saves
        );
        assert_eq!(resolve_saves_dir(&saves, DEFAULT_TITLE_ID).unwrap(), saves);

        let inv = scan_saves(&saves);
        assert_eq!(inv.slots.len(), 1);
        assert_eq!(inv.containers, 2);
        assert_eq!(inv.labels, vec!["Slot 1 - Beach".to_owned()]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn import_merges_absent_slots_creates_backup_and_restores_cleanly() {
        let sandbox = temp_test_dir("import");
        let src_port = sandbox.join("vodka");
        let dst_root = sandbox.join("rafx");

        let src_saves = src_port.join("data").join(DEFAULT_TITLE_ID).join("saves");
        let dst_saves = dst_root.join("data").join(DEFAULT_TITLE_ID).join("saves");

        write_versioned_slot(&src_saves, "SARC0001", "Imported Slot 1", b"imported-data");
        write_versioned_slot(&dst_saves, "SARC0001", "Old Slot 1", b"old-data");
        write_versioned_slot(&dst_saves, "SARC0002", "Existing Slot 2", b"kept-slot2");

        let preview = preview_import(&src_saves, "VODKA", &dst_root, DEFAULT_TITLE_ID).unwrap();
        assert_eq!(preview.incoming_slots, 1);
        assert_eq!(preview.replaced_slots, vec!["SARC0001".to_owned()]);
        assert_eq!(preview.preserved_slots, 1);

        let outcome = import_saves(&src_saves, "VODKA", &dst_root, DEFAULT_TITLE_ID, true).unwrap();
        assert_eq!(outcome.slots, 2);
        let backup_name = outcome.backup_dir.expect("backup created");

        let state_after = read_current_state_in(&dst_root, DEFAULT_TITLE_ID);
        assert_eq!(state_after.story_slots, 2);
        assert!(state_after.slot_labels.contains(&"Imported Slot 1".to_owned()));
        assert!(state_after.slot_labels.contains(&"Existing Slot 2".to_owned()));

        // Restore original backup and verify SARC0001 reverts to "Old Slot 1".
        restore_backup(&backup_name, &dst_root, DEFAULT_TITLE_ID).unwrap();
        let restored = read_current_state_in(&dst_root, DEFAULT_TITLE_ID);
        assert_eq!(restored.story_slots, 2);
        assert!(restored.slot_labels.contains(&"Old Slot 1".to_owned()));
        assert!(!restored.slot_labels.contains(&"Imported Slot 1".to_owned()));

        let _ = fs::remove_dir_all(&sandbox);
    }

    #[test]
    fn self_overlap_import_is_rejected_without_touching_saves() {
        let sandbox = temp_test_dir("overlap");
        let saves = sandbox.join("data").join(DEFAULT_TITLE_ID).join("saves");
        write_versioned_slot(&saves, "SARC0001", "Active", b"live");
        let err = preview_import(&saves, "Self", &sandbox, DEFAULT_TITLE_ID).unwrap_err();
        assert!(err.contains("separate"));
        let _ = fs::remove_dir_all(&sandbox);
    }
}
