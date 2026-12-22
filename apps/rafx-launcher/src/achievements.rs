//! Launcher-side reader for playtime stats (`stats.json`), tracked Xbox
//! achievements (`achievements.json`), and Xbox preview toast playback.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::i18n::{Language, tr};
use crate::settings::{self, AchievementPosition};

include!("../../../crates/rafx-game/src/achievements_table.rs");

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct StatsFile {
    pub total_playtime_secs: u64,
    pub last_session_secs: u64,
    pub sessions: u64,
    pub last_played_unix: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AchievementProgress {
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

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct AchievementsFile {
    items: Vec<AchievementProgress>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CatalogItem {
    pub id: u32,
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct CatalogFile {
    items: Vec<CatalogItem>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AchievementFilter {
    #[default]
    All,
    Unlocked,
    InProgress,
    Locked,
}

impl AchievementFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Unlocked, Self::InProgress, Self::Locked];

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::All => tr(lang, "Todas", "All"),
            Self::Unlocked => tr(lang, "Desbloqueadas", "Unlocked"),
            Self::InProgress => tr(lang, "Em progresso", "In progress"),
            Self::Locked => tr(lang, "Bloqueadas", "Locked"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct InfoState {
    pub title_id: String,
    pub data_dir: PathBuf,
    pub stats: StatsFile,
    pub progress: HashMap<u32, AchievementProgress>,
    pub catalog: HashMap<u32, CatalogItem>,
}

#[derive(Debug, Clone)]
pub struct XboxPreviewToast {
    pub started: Instant,
    pub duration: Duration,
    pub header: String,
    pub title: String,
    pub badge: String,
    pub is_platinum: bool,
    pub top_pos: bool,
}

pub fn load_info_state(game_exe: Option<&Path>) -> InfoState {
    let title_id = settings::title_id_hex(game_exe);
    let data_dir = settings::base_dir().join("data").join(&title_id);

    let stats = std::fs::read_to_string(data_dir.join("stats.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let progress_vec = std::fs::read_to_string(data_dir.join("achievements.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<AchievementsFile>(&s).ok())
        .map(|f| f.items)
        .unwrap_or_default();
    let progress = progress_vec.into_iter().map(|p| (p.id, p)).collect();

    let catalog_vec = std::fs::read_to_string(data_dir.join("achievements_catalog.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<CatalogFile>(&s).ok())
        .map(|f| f.items)
        .unwrap_or_default();
    let catalog = catalog_vec
        .into_iter()
        .filter(|c| !c.name.trim().is_empty())
        .map(|c| (c.id, c))
        .collect();

    InfoState {
        title_id,
        data_dir,
        stats,
        progress,
        catalog,
    }
}

pub fn format_duration(secs: u64, lang: Language) -> String {
    if secs == 0 {
        return tr(lang, "0 min", "0m").to_owned();
    }
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    let rem = secs % 60;
    if hours > 0 {
        format!("{hours}h {mins:02}m")
    } else if mins > 0 {
        format!("{mins}m {rem:02}s")
    } else {
        format!("{rem}s")
    }
}

pub fn play_xbox_chime() {
    #[cfg(windows)]
    {
        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_MEMORY: u32 = 0x0004;
        #[link(name = "winmm")]
        unsafe extern "system" {
            fn PlaySoundW(psz_sound: *const u16, hmod: *const core::ffi::c_void, fdw_sound: u32) -> i32;
        }
        let wav = crate::assets::XBOX_CHIME_WAV;
        let _ = std::thread::Builder::new().name("rafx-launcher-chime".into()).spawn(move || {
            // SAFETY: static WAV asset outlives async WinMM playback.
            unsafe {
                PlaySoundW(
                    wav.as_ptr().cast::<u16>(),
                    std::ptr::null(),
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                );
            }
        });
    }
}

pub fn trigger_preview(
    lang: Language,
    pos: AchievementPosition,
    with_sound: bool,
) -> XboxPreviewToast {
    if with_sound {
        play_xbox_chime();
    }
    let sample = ALL.get(1).map_or("Just Like Paradise", |def| def.title);
    XboxPreviewToast {
        started: Instant::now(),
        duration: Duration::from_millis(4500),
        header: tr(lang, "Conquista desbloqueada", "Achievement unlocked").to_owned(),
        title: format!("{sample} · Grand Theft Auto VI"),
        badge: "#01".to_owned(),
        is_platinum: false,
        top_pos: pos == AchievementPosition::Top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_deserializes_stats_and_achievements_json() {
        let stats: StatsFile = serde_json::from_str(
            r#"{"version":1,"total_playtime_secs":7265,"last_session_secs":65,"sessions":3,"last_played_unix":1797950000}"#,
        )
        .unwrap();
        assert_eq!(stats.total_playtime_secs, 7265);
        assert_eq!(stats.sessions, 3);

        let achs: AchievementsFile = serde_json::from_str(
            r#"{"version":1,"items":[{"id":14,"idx":14,"joaat":3211891813,"percent":40,"cur_steps":100,"target_steps":250,"unlocked":false,"unlocked_unix":null,"updated_unix":1797950000}]}"#,
        )
        .unwrap();
        assert_eq!(achs.items.len(), 1);
        assert_eq!(achs.items[0].cur_steps, 100);
        assert_eq!(ALL.len(), TOTAL_XBOX + 1);
        assert_eq!(ALL[0].title, "Vice Got a Price!");
        assert_eq!(ALL[1].title, "Just Like Paradise");
    }

    #[test]
    fn duration_formatting_is_clean() {
        assert_eq!(format_duration(0, Language::En), "0m");
        assert_eq!(format_duration(45, Language::PtBr), "45s");
        assert_eq!(format_duration(125, Language::PtBr), "2m 05s");
        assert_eq!(format_duration(3725, Language::En), "1h 02m");
    }
}
