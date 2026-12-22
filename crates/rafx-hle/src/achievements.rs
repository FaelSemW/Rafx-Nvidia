//! Offline Xbox achievement tracker, persistent monotonic store (`achievements.json`),
//! `.data` memory hydrator, and `token_async` fallback listener.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "achievements.json";
pub const MOST_BODY: usize = 64 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressEntry {
    pub id: u32,
    pub idx: u32,
    pub joaat: u32,
    pub percent: u32,
    pub cur_steps: u32,
    pub target_steps: u32,
    pub unlocked: bool,
    pub unlocked_unix: Option<u64>,
    pub updated_unix: u64,
}

#[derive(Default)]
struct Store {
    loaded: bool,
    entries: BTreeMap<u32, ProgressEntry>,
}

static STORE: Mutex<Store> = Mutex::new(Store {
    loaded: false,
    entries: BTreeMap::new(),
});

static HYDRATED: AtomicBool = AtomicBool::new(false);

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn storage_path() -> PathBuf {
    crate::runtime::title().settings_file().with_file_name(FILE)
}

fn achievement_labels() -> (&'static str, &'static str) {
    static LABELS: OnceLock<(String, String)> = OnceLock::new();
    let (h, s) = LABELS.get_or_init(|| {
        let header = std::env::var("RAFX_ACHIEVEMENT_LABEL")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "Achievement unlocked".to_owned());
        let singular = std::env::var("RAFX_ACHIEVEMENT_SINGULAR")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "Achievement".to_owned());
        (header, singular)
    });
    (&h, &s)
}

fn custom_title_for(id: u32) -> Option<String> {
    static NAMES: OnceLock<BTreeMap<u32, String>> = OnceLock::new();
    let map = NAMES.get_or_init(|| {
        let path = storage_path().with_file_name("achievements_catalog.json");
        let Ok(text) = std::fs::read_to_string(path) else {
            return BTreeMap::new();
        };
        parse_catalog_names(&text)
    });
    map.get(&id).cloned()
}

fn parse_catalog_names(text: &str) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    for obj in text.split('{').skip(1) {
        let obj = obj.split_once('}').map_or(obj, |(o, _)| o);
        let Some(id) = parse_u64(obj, "id").and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        if let Some(name) = parse_string(obj, "name")
            && !name.trim().is_empty()
        {
            out.insert(id, name);
        }
    }
    out
}

fn ensure_loaded(store: &mut Store) {
    if store.loaded {
        return;
    }
    store.loaded = true;
    let path = storage_path();
    if let Ok(text) = std::fs::read_to_string(&path) {
        store.entries = parse_json(&text);
    }
}

fn write_store(path: &PathBuf, entries: &BTreeMap<u32, ProgressEntry>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.new");
    if let Err(e) = std::fs::write(&tmp, serialize_json(entries)).and_then(|()| std::fs::rename(&tmp, path)) {
        tracing::warn!(error = %e, path = %path.display(), "achievements: failed to write progress");
    }
}

fn merge_entry(
    entries: &mut BTreeMap<u32, ProgressEntry>,
    idx: u32,
    xbox_id: u32,
    joaat: u32,
    percent: u32,
    cur_steps: u32,
    target_steps: u32,
    unlocked_flag: bool,
    now: u64,
) -> (bool, bool, ProgressEntry) {
    let canonical = rafx_game::achievements::by_id(xbox_id);
    let idx = canonical.map_or(idx, |c| c.idx);
    let joaat = canonical.map_or(joaat, |c| c.joaat);
    let target = canonical
        .map_or(target_steps, |c| c.target_steps)
        .max(target_steps)
        .max(1);

    let pct_clamped = percent.min(100);
    let unlocked = unlocked_flag || pct_clamped >= 100;
    let norm_pct = if unlocked { 100 } else { pct_clamped };
    let norm_steps = if unlocked {
        target.max(cur_steps)
    } else {
        cur_steps.min(target)
    };

    let mut dirty = false;
    let mut newly_unlocked = false;

    let entry = entries.entry(xbox_id).or_insert_with(|| {
        dirty = true;
        ProgressEntry {
            id: xbox_id,
            idx,
            joaat,
            percent: 0,
            cur_steps: 0,
            target_steps: target,
            unlocked: false,
            unlocked_unix: None,
            updated_unix: now,
        }
    });

    if entry.target_steps != target {
        entry.target_steps = target;
        dirty = true;
    }
    if norm_pct > entry.percent {
        entry.percent = norm_pct;
        dirty = true;
    }
    if norm_steps > entry.cur_steps {
        entry.cur_steps = norm_steps;
        dirty = true;
    }
    if unlocked && !entry.unlocked {
        entry.unlocked = true;
        entry.percent = 100;
        entry.cur_steps = entry.target_steps.max(entry.cur_steps);
        if entry.unlocked_unix.is_none() {
            entry.unlocked_unix = Some(now);
        }
        newly_unlocked = true;
        dirty = true;
    }
    if dirty {
        entry.updated_unix = now;
    }
    (dirty, newly_unlocked, entry.clone())
}

/// Records an in-game achievement step or unlock update (called directly from the title hook
/// or from the `token_async` fallback). Fires an Xbox toast once when transitioning to unlocked.
pub fn record_slot_update(
    idx: u32,
    xbox_id: u32,
    joaat: u32,
    percent: u32,
    cur_steps: u32,
    target_steps: u32,
    unlocked_flag: bool,
) {
    if xbox_id == 0 || (xbox_id > rafx_game::achievements::TOTAL_XBOX as u32 && xbox_id != 1000) {
        return;
    }
    let now = unix_now();
    let (dirty, newly_unlocked, snapshot) = {
        let mut store = STORE.lock().unwrap_or_else(PoisonError::into_inner);
        ensure_loaded(&mut store);
        merge_entry(
            &mut store.entries,
            idx,
            xbox_id,
            joaat,
            percent,
            cur_steps,
            target_steps,
            unlocked_flag,
            now,
        )
    };

    if dirty {
        let path = storage_path();
        let store = STORE.lock().unwrap_or_else(PoisonError::into_inner);
        write_store(&path, &store.entries);
    }

    if newly_unlocked {
        tracing::info!(
            id = snapshot.id,
            idx = snapshot.idx,
            steps = snapshot.cur_steps,
            target = snapshot.target_steps,
            "achievements: unlocked"
        );
        emit_toast(&snapshot);
    } else if dirty {
        tracing::debug!(
            id = snapshot.id,
            percent = snapshot.percent,
            steps = snapshot.cur_steps,
            target = snapshot.target_steps,
            "achievements: progress updated"
        );
    }
}

fn emit_toast(entry: &ProgressEntry) {
    let (header, singular) = achievement_labels();
    let is_platinum = entry.id == 1000;
    let built_in_title = rafx_game::achievements::by_id(entry.id).map(|def| def.title.to_owned());
    let title = custom_title_for(entry.id)
        .or(built_in_title)
        .unwrap_or_else(|| {
            if is_platinum {
                "100% Platinum".to_owned()
            } else if entry.target_steps > 1 {
                format!("{singular} #{:02} ({}/{})", entry.id, entry.cur_steps, entry.target_steps)
            } else {
                format!("{singular} #{:02}", entry.id)
            }
        });
    let badge = if is_platinum {
        "100%".to_owned()
    } else {
        format!("#{:02}", entry.id)
    };

    rafx_gpu::overlay::push_achievement(rafx_gpu::overlay::AchievementToast {
        id: entry.id,
        header: header.to_owned(),
        title,
        badge,
        is_platinum,
    });
}

/// Restores saved achievement state into the title's `.data` `CAchievement` array once initialized.
///
/// # Safety
/// `table_base` must point to the 55-entry (`0x28`-byte stride) `.data` table in the mapped title image.
pub unsafe fn hydrate_table(table_base: usize) {
    if table_base == 0 || HYDRATED.load(Ordering::Acquire) {
        return;
    }
    const STRIDE: usize = 0x28;
    const OFF_JOAAT: usize = 0x08;
    const OFF_IDX: usize = 0x0c;
    const OFF_XBOX_ID: usize = 0x10;
    const OFF_PERCENT: usize = 0x14;
    const OFF_CUR_STEPS: usize = 0x18;
    const OFF_TARGET_STEPS: usize = 0x1c;
    const OFF_UNLOCKED: usize = 0x20;

    // Validate slot 1 signature before mutating any field (confirms CRT initializer already ran).
    let slot1 = (table_base + STRIDE) as *const u8;
    // SAFETY: caller guarantees `table_base` points to the mapped `.data` table.
    let (s1_joaat, s1_idx, s1_id) = unsafe {
        (
            slot1.add(OFF_JOAAT).cast::<u32>().read_unaligned(),
            slot1.add(OFF_IDX).cast::<u32>().read_unaligned(),
            slot1.add(OFF_XBOX_ID).cast::<u32>().read_unaligned(),
        )
    };
    if s1_idx != 1 || s1_id != 1 || s1_joaat != 0xaf85_0e8d {
        return;
    }

    if HYDRATED.swap(true, Ordering::AcqRel) {
        return;
    }

    let snapshot = {
        let mut store = STORE.lock().unwrap_or_else(PoisonError::into_inner);
        ensure_loaded(&mut store);
        store.entries.clone()
    };
    if snapshot.is_empty() {
        return;
    }

    let mut applied = 0usize;
    for i in 0..rafx_game::achievements::ALL.len() {
        let ptr = (table_base + i * STRIDE) as *mut u8;
        // SAFETY: `i < 55` lies within the validated 55-entry `.data` table.
        unsafe {
            let xbox_id = ptr.add(OFF_XBOX_ID).cast::<u32>().read_unaligned();
            let Some(saved) = snapshot.get(&xbox_id) else {
                continue;
            };
            let target = ptr.add(OFF_TARGET_STEPS).cast::<u32>().read_unaligned().max(1);
            let cur_pct = ptr.add(OFF_PERCENT).cast::<u32>().read_unaligned();
            let cur_steps = ptr.add(OFF_CUR_STEPS).cast::<u32>().read_unaligned();
            let cur_unlk = ptr.add(OFF_UNLOCKED).read();

            if saved.percent > cur_pct {
                ptr.add(OFF_PERCENT).cast::<u32>().write_unaligned(saved.percent.min(100));
            }
            if saved.cur_steps > cur_steps {
                ptr.add(OFF_CUR_STEPS).cast::<u32>().write_unaligned(saved.cur_steps.min(target));
            }
            if saved.unlocked && (cur_unlk & 1) == 0 {
                ptr.add(OFF_UNLOCKED).write(cur_unlk | 1);
            }
            applied += 1;
        }
    }
    if applied > 0 {
        tracing::info!(applied, "achievements: hydrated saved progress into title table");
    }
}

/// Checks if an `XUserGetTokenAndSignatureAsync` call targets Xbox Live achievements update.
pub fn is_update(method: &str, url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    let Some(path) = url.strip_prefix("https://achievements.xboxlive.com/") else {
        return false;
    };
    method.eq_ignore_ascii_case("POST")
        && path.starts_with("users/")
        && path.contains("/achievements/")
        && path.ends_with("/update")
}

/// Parses an XSAPI JSON achievements update payload as a universal fallback.
pub fn record_http_update(body: &[u8]) {
    let Ok(text) = std::str::from_utf8(body) else {
        return;
    };
    let Some((_, list)) = text.split_once("\"achievements\"") else {
        return;
    };
    let list = list.split_once(']').map_or(list, |(items, _)| items);
    for object in list.split('{').skip(1) {
        let object = object.split_once('}').map_or(object, |(o, _)| o);
        let Some(id) = parse_u64(object, "id").and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        let Some(percent) = parse_u64(object, "percentComplete").map(|v| (v.min(100)) as u32) else {
            continue;
        };
        let canonical = rafx_game::achievements::by_id(id);
        let target = canonical.map_or(1, |c| c.target_steps);
        let steps = if percent >= 100 {
            target
        } else {
            ((u64::from(target) * u64::from(percent)) / 100) as u32
        };
        record_slot_update(
            canonical.map_or(id, |c| c.idx),
            id,
            canonical.map_or(0, |c| c.joaat),
            percent,
            steps,
            target,
            percent >= 100,
        );
    }
}

pub fn serialize_json(entries: &BTreeMap<u32, ProgressEntry>) -> String {
    let mut out = String::from("{\n  \"version\": 1,\n  \"items\": [\n");
    let len = entries.len();
    for (i, entry) in entries.values().enumerate() {
        let unlocked_unix = match entry.unlocked_unix {
            Some(ts) => ts.to_string(),
            None => "null".to_owned(),
        };
        let comma = if i + 1 < len { "," } else { "" };
        out.push_str(&format!(
            "    {{\"id\": {}, \"idx\": {}, \"joaat\": {}, \"percent\": {}, \"cur_steps\": {}, \"target_steps\": {}, \"unlocked\": {}, \"unlocked_unix\": {}, \"updated_unix\": {}}}{}\n",
            entry.id,
            entry.idx,
            entry.joaat,
            entry.percent,
            entry.cur_steps,
            entry.target_steps,
            entry.unlocked,
            unlocked_unix,
            entry.updated_unix,
            comma
        ));
    }
    out.push_str("  ]\n}\n");
    out
}

pub fn parse_json(text: &str) -> BTreeMap<u32, ProgressEntry> {
    let mut out = BTreeMap::new();
    let Some((_, list)) = text.split_once("\"items\"") else {
        return out;
    };
    let list = list.split_once(']').map_or(list, |(items, _)| items);
    for object in list.split('{').skip(1) {
        let object = object.split_once('}').map_or(object, |(o, _)| o);
        let Some(id) = parse_u64(object, "id").and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        let idx = parse_u64(object, "idx").and_then(|v| u32::try_from(v).ok()).unwrap_or(id);
        let joaat = parse_u64(object, "joaat").and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
        let percent = parse_u64(object, "percent").map_or(0, |v| v.min(100) as u32);
        let cur_steps = parse_u64(object, "cur_steps").and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
        let target_steps = parse_u64(object, "target_steps").and_then(|v| u32::try_from(v).ok()).unwrap_or(1).max(1);
        let unlocked = parse_bool(object, "unlocked").unwrap_or(percent >= 100);
        let unlocked_unix = parse_u64(object, "unlocked_unix");
        let updated_unix = parse_u64(object, "updated_unix").unwrap_or(0);
        out.insert(
            id,
            ProgressEntry {
                id,
                idx,
                joaat,
                percent: if unlocked { 100 } else { percent },
                cur_steps: if unlocked { target_steps.max(cur_steps) } else { cur_steps },
                target_steps,
                unlocked,
                unlocked_unix,
                updated_unix,
            },
        );
    }
    out
}

fn parse_u64(object: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let rest = object.split_once(&needle)?.1.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    if rest.starts_with("null") {
        return None;
    }
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn parse_bool(object: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\"");
    let rest = object.split_once(&needle)?.1.trim_start().strip_prefix(':')?.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn parse_string(object: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let rest = object.split_once(&needle)?.1.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for ch in rest.chars() {
        if esc {
            out.push(match ch {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            });
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotonic_merge_never_regresses_or_reunlocks() {
        let mut map = BTreeMap::new();
        let (dirty1, unlock1, e1) = merge_entry(&mut map, 14, 14, 0, 40, 100, 250, false, 1000);
        assert!(dirty1 && !unlock1);
        assert_eq!(e1.percent, 40);
        assert_eq!(e1.cur_steps, 100);

        // Regression must not lower saved progress.
        let (dirty2, unlock2, e2) = merge_entry(&mut map, 14, 14, 0, 20, 50, 250, false, 1010);
        assert!(!dirty2 && !unlock2);
        assert_eq!(e2.cur_steps, 100);

        // Unlock transitions once.
        let (dirty3, unlock3, e3) = merge_entry(&mut map, 14, 14, 0, 100, 250, 250, true, 1020);
        assert!(dirty3 && unlock3);
        assert!(e3.unlocked);
        assert_eq!(e3.unlocked_unix, Some(1020));

        // Repeated unlock does not re-trigger toast.
        let (dirty4, unlock4, _) = merge_entry(&mut map, 14, 14, 0, 100, 250, 250, true, 1030);
        assert!(!dirty4 && !unlock4);
    }

    #[test]
    fn json_round_trip_preserves_all_fields() {
        let mut map = BTreeMap::new();
        merge_entry(&mut map, 14, 14, 0xbf71_9465, 60, 150, 250, false, 1111);
        merge_entry(&mut map, 12, 12, 0xcabd_2838, 100, 1, 1, true, 2222);
        let text = serialize_json(&map);
        let parsed = parse_json(&text);
        assert_eq!(parsed, map);
    }

    #[test]
    fn update_url_matching() {
        let url = "https://achievements.xboxlive.com/users/xuid(1)/achievements/scid/update";
        assert!(is_update("POST", url));
        assert!(!is_update("GET", url));
        assert!(!is_update("POST", "https://example.com/update"));
    }
}
