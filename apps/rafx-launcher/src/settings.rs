//! What the launcher remembers between runs, in
//! `%LOCALAPPDATA%\RafxNvidiaBenchmark\launcher.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use crate::i18n::Language;
use crate::i18n::tr;

/// The console the title believes it runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Console {
    SeriesS,
    SeriesX,
}

impl Console {
    pub fn flag(self) -> &'static str {
        match self {
            Console::SeriesS => "series-s",
            Console::SeriesX => "series-x",
        }
    }
}

/// How the player wants to play.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputKind {
    #[default]
    Auto,
    Controller,
    Keyboard,
    PlayStation,
}

impl InputKind {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            InputKind::Auto => tr(lang, "Automático (Teclado + Xbox + DualSense)", "Automatic (KBM + Xbox + DualSense)"),
            InputKind::Controller => tr(lang, "Controle Xbox", "Xbox Controller"),
            InputKind::Keyboard => tr(lang, "Teclado e mouse", "Keyboard & Mouse"),
            InputKind::PlayStation => "DualSense / PS5",
        }
    }

    /// Detailed description shown under the input selector.
    pub fn hint(self, lang: Language) -> &'static str {
        match self {
            InputKind::Auto => tr(
                lang,
                "Alterna controles e ícones na tela em tempo real entre Teclado/Mouse, Xbox e DualSense sem reiniciar o jogo.",
                "Switches controls and button prompts live between Keyboard/Mouse, Xbox, and PlayStation DualSense without restarting.",
            ),
            _ => self.label(lang),
        }
    }

    /// The `RAFX_MNK` value this choice asks for.
    pub fn controls(self) -> &'static str {
        match self {
            InputKind::Auto | InputKind::Keyboard => "1",
            InputKind::Controller | InputKind::PlayStation => "0",
        }
    }

    /// The `RAFX_PROMPTS` value this choice asks for.
    pub fn prompts(self) -> &'static str {
        match self {
            InputKind::Auto => "auto",
            InputKind::Controller => "xbox",
            InputKind::Keyboard => "keys",
            InputKind::PlayStation => "playstation",
        }
    }

    /// Whether PlayStation DualSense native support should be active by default.
    pub fn dualsense_on(self, mode: DualSenseMode) -> bool {
        match mode {
            DualSenseMode::Off => false,
            DualSenseMode::Auto => matches!(self, InputKind::Auto | InputKind::PlayStation),
            DualSenseMode::NativeHid | DualSenseMode::Sdl => true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DualSenseMode {
    #[default]
    Auto,
    NativeHid,
    Sdl,
    Off,
}

impl DualSenseMode {
    pub const ALL: [Self; 4] = [Self::Auto, Self::NativeHid, Self::Sdl, Self::Off];

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Auto => tr(lang, "Automático", "Auto"),
            Self::NativeHid => "HID Nativo",
            Self::Sdl => "SDL3",
            Self::Off => tr(lang, "Desligado", "Off"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerStrength {
    Off,
    Light,
    Medium,
    #[default]
    Strong,
}

impl TriggerStrength {
    pub const ALL: [Self; 4] = [Self::Off, Self::Light, Self::Medium, Self::Strong];

    pub fn env_value(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Light => "weak",
            Self::Medium => "medium",
            Self::Strong => "strong",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Off => tr(lang, "Desligado", "Off"),
            Self::Light => tr(lang, "Leve", "Light"),
            Self::Medium => tr(lang, "Médio", "Medium"),
            Self::Strong => tr(lang, "Forte (PS5)", "Strong (PS5)"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightbarMode {
    #[default]
    Dynamic,
    Off,
    Pink,
    Lavender,
    Mint,
    Gold,
}

impl LightbarMode {
    pub const ALL: [Self; 6] = [Self::Dynamic, Self::Off, Self::Pink, Self::Lavender, Self::Mint, Self::Gold];

    pub fn env_value(self) -> &'static str {
        match self {
            Self::Dynamic => "dynamic",
            Self::Off => "off",
            Self::Pink => "#f4a3c8",
            Self::Lavender => "#c3abec",
            Self::Mint => "#93e6c2",
            Self::Gold => "#f3c874",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Dynamic => tr(lang, "Dinâmica (jogo)", "Dynamic (in-game)"),
            Self::Off => tr(lang, "Desligada", "Off"),
            Self::Pink => "Pink (#F4A3C8)",
            Self::Lavender => "Lavender (#C3ABEC)",
            Self::Mint => "Mint (#93E6C2)",
            Self::Gold => "Gold (#F3C874)",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchpadMode {
    #[default]
    Auto,
    MapOnly,
    Split,
    Off,
}

impl TouchpadMode {
    pub const ALL: [Self; 4] = [Self::Auto, Self::MapOnly, Self::Split, Self::Off];

    pub fn env_value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::MapOnly => "map",
            Self::Split => "split",
            Self::Off => "off",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Auto => tr(lang, "Automático (mapa + swipes)", "Auto (map + swipes)"),
            Self::MapOnly => tr(lang, "Apenas mapa", "Map only"),
            Self::Split => tr(lang, "Dividido (esq/dir)", "Split click"),
            Self::Off => tr(lang, "Desligado", "Off"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameLanguage {
    #[default]
    Auto,
    En,
    PtBr,
    Es,
    EsMx,
    Fr,
    De,
    It,
    Pl,
    Ru,
    Ja,
    Ko,
    ZhCn,
    ZhTw,
}

impl GameLanguage {
    pub const ALL: [Self; 14] = [
        Self::Auto, Self::En, Self::PtBr, Self::Es, Self::EsMx, Self::Fr, Self::De, Self::It,
        Self::Pl, Self::Ru, Self::Ja, Self::Ko, Self::ZhCn, Self::ZhTw,
    ];

    pub const fn locale_tag(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::En => Some("en-US"),
            Self::PtBr => Some("pt-BR"),
            Self::Es => Some("es-ES"),
            Self::EsMx => Some("es-MX"),
            Self::Fr => Some("fr-FR"),
            Self::De => Some("de-DE"),
            Self::It => Some("it-IT"),
            Self::Pl => Some("pl-PL"),
            Self::Ru => Some("ru-RU"),
            Self::Ja => Some("ja-JP"),
            Self::Ko => Some("ko-KR"),
            Self::ZhCn => Some("zh-CN"),
            Self::ZhTw => Some("zh-TW"),
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Auto => tr(lang, "Automático (Sistema)", "Auto (System)"),
            Self::En => "English",
            Self::PtBr => "Português (Brasil)",
            Self::Es => "Español (España)",
            Self::EsMx => "Español (México)",
            Self::Fr => "Français",
            Self::De => "Deutsch",
            Self::It => "Italiano",
            Self::Pl => "Polski",
            Self::Ru => "Русский",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::ZhCn => "简体中文",
            Self::ZhTw => "繁體中文",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DlssPreset {
    #[default]
    Default,
    E,
    J,
    K,
    M,
}

impl DlssPreset {
    pub const ALL: [Self; 5] = [Self::Default, Self::E, Self::J, Self::K, Self::M];

    pub const fn value(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::E => Some("E"),
            Self::J => Some("J"),
            Self::K => Some("K"),
            Self::M => Some("M"),
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Default => tr(lang, "Padrão", "Default"),
            Self::E => "Preset E (CNN)",
            Self::J => "Preset J (Transformer)",
            Self::K => "Preset K (Latest)",
            Self::M => "Preset M (Experimental)",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DlssInt8Mode {
    #[default]
    Off,
    AutoPrecision,
    AutoPerformance,
    MInt8,
    MPerf,
    LInt8,
    LPerf,
}

impl DlssInt8Mode {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::AutoPrecision,
        Self::AutoPerformance,
        Self::MInt8,
        Self::MPerf,
        Self::LInt8,
        Self::LPerf,
    ];

    pub const fn env_value(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::AutoPrecision => Some("auto-precision"),
            Self::AutoPerformance => Some("auto-performance"),
            Self::MInt8 => Some("m-int8"),
            Self::MPerf => Some("m-perf"),
            Self::LInt8 => Some("l-int8"),
            Self::LPerf => Some("l-perf"),
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Off => tr(lang, "Desligado", "Off"),
            Self::AutoPrecision => "Auto Precision (INT8)",
            Self::AutoPerformance => "Auto Performance",
            Self::MInt8 => "Preset M Precision",
            Self::MPerf => "Preset M Performance",
            Self::LInt8 => "Preset L Precision",
            Self::LPerf => "Preset L Performance",
        }
    }
}

fn default_true() -> bool {
    true
}

fn deserialize_dlss_int8<'de, D>(deserializer: D) -> Result<DlssInt8Mode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum LegacyOrMode {
        Bool(bool),
        Mode(DlssInt8Mode),
        Other(serde_json::Value),
    }
    Ok(match LegacyOrMode::deserialize(deserializer)? {
        LegacyOrMode::Bool(false) => DlssInt8Mode::Off,
        LegacyOrMode::Bool(true) => DlssInt8Mode::AutoPrecision,
        LegacyOrMode::Mode(m) => m,
        LegacyOrMode::Other(_) => DlssInt8Mode::Off,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VSyncMode {
    #[default]
    Default,
    On,
    Off,
}

impl VSyncMode {
    pub const ALL: [Self; 3] = [Self::Default, Self::On, Self::Off];

    pub const fn value(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::On => Some("1"),
            Self::Off => Some("0"),
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Default => tr(lang, "Padrão", "Default"),
            Self::On => tr(lang, "Ligado", "On"),
            Self::Off => tr(lang, "Desligado", "Off"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AsyncComputeMode {
    #[default]
    Default,
    On,
    Off,
}

impl AsyncComputeMode {
    pub const ALL: [Self; 3] = [Self::Default, Self::On, Self::Off];

    pub const fn value(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::On => Some("1"),
            Self::Off => Some("0"),
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Default => tr(lang, "Padrão", "Default"),
            Self::On => tr(lang, "Ligado", "On"),
            Self::Off => tr(lang, "Desligado", "Off"),
        }
    }
}

/// Hardware ray tracing master switch (`RAFX_RT`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RayTracingMode {
    #[default]
    Hardware,
    Off,
}

impl RayTracingMode {
    pub const ALL: [Self; 2] = [Self::Hardware, Self::Off];

    pub const fn env_value(self) -> &'static str {
        match self {
            Self::Hardware => "hardware",
            Self::Off => "off",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Hardware => "Hardware (DXR)",
            Self::Off => tr(lang, "Desligado", "Off"),
        }
    }

    pub fn short_label(self, lang: Language) -> &'static str {
        match self {
            Self::Hardware => "RT Hardware",
            Self::Off => tr(lang, "RT Off", "RT Off"),
        }
    }
}

/// Controls GPU-side BVH fast-trace skips (`RAFX_RT_FAST_TRACE`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RtFastTraceMode {
    #[default]
    Auto,
    All,
    Off,
}

impl RtFastTraceMode {
    pub const ALL: [Self; 3] = [Self::Auto, Self::All, Self::Off];

    pub const fn env_value(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::All => Some("all"),
            Self::Off => Some("off"),
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Auto => "Auto (TLAS)",
            Self::All => tr(lang, "Tudo (TLAS + Shader)", "All (TLAS + Shader)"),
            Self::Off => tr(lang, "Desligado (Sempre Refazer)", "Off (Always Rebuild)"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccentTint {
    #[default]
    Pink,
    Lavender,
    Mint,
    Gold,
}

impl AccentTint {
    pub const ALL: [Self; 4] = [Self::Pink, Self::Lavender, Self::Mint, Self::Gold];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pink => "Kuromi Pink",
            Self::Lavender => "Midnight Lavender",
            Self::Mint => "Neon Mint",
            Self::Gold => "Starlight Gold",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AchievementPosition {
    #[default]
    Bottom,
    Top,
}

impl AchievementPosition {
    pub const ALL: [Self; 2] = [Self::Bottom, Self::Top];

    pub const fn env_value(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Bottom => tr(lang, "Inferior central (Xbox)", "Bottom center (Xbox)"),
            Self::Top => tr(lang, "Superior central", "Top center"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerfCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl PerfCorner {
    pub const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::TopLeft => tr(lang, "Superior esquerdo", "Top left"),
            Self::TopRight => tr(lang, "Superior direito", "Top right"),
            Self::BottomLeft => tr(lang, "Inferior esquerdo", "Bottom left"),
            Self::BottomRight => tr(lang, "Inferior direito", "Bottom right"),
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            Self::TopLeft => "tl",
            Self::TopRight => "tr",
            Self::BottomLeft => "bl",
            Self::BottomRight => "br",
        }
    }

    pub fn ini_name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "top-right" | "tr" => Self::TopRight,
            "bottom-left" | "bl" => Self::BottomLeft,
            "bottom-right" | "br" => Self::BottomRight,
            _ => Self::TopLeft,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    /// The title executable last found or picked.
    pub game_exe: Option<PathBuf>,
    pub console: Console,
    pub input: InputKind,
    /// The NVIDIA shader heap last applied, in MiB.
    pub heap_mb: u32,
    /// Grants offline XStore durable entitlement for Ultimate Edition Upgrade (`9PN4LLBR8RCH`).
    pub ultimate_edition: bool,
    /// Grants offline XStore durable entitlement for Vice City Pack (`9PLVSSH8849X`).
    pub vice_city_pack: bool,
    /// Discord Rich Presence: whether it shows.
    pub discord: bool,
    pub perf_visible: bool,
    pub perf_scale: u32,
    pub perf_corner: PerfCorner,
    pub perf_opacity: u32,
    pub menu_scale: u32,
    /// DualSense & input options.
    pub dualsense_mode: DualSenseMode,
    pub ds_triggers: bool,
    pub ds_trigger_strength: TriggerStrength,
    pub ds_trigger_rumble: bool,
    pub ds_haptics: bool,
    pub haptics_gain_db: i8,
    pub ds_lightbar: LightbarMode,
    pub ds_touchpad: TouchpadMode,
    /// Game & engine options.
    pub game_language: GameLanguage,
    pub weather_fix: bool,
    pub async_compute: AsyncComputeMode,
    pub lazy_pipelines: bool,
    pub kept_mips_mb: u32,
    pub dstorage_cache_gb: u32,
    pub dlss_preset: DlssPreset,
    #[serde(default, deserialize_with = "deserialize_dlss_int8")]
    pub dlss_int8: DlssInt8Mode,
    #[serde(default = "default_true")]
    pub dlss_int8_fg: bool,
    pub dlss_int8_dir: Option<PathBuf>,
    pub mfg_unlocker: bool,
    pub mfg_unlocker_dll: Option<PathBuf>,
    pub xess_dir: Option<PathBuf>,
    pub gpu_dred: bool,
    pub ray_tracing: RayTracingMode,
    pub rt_fast_trace: RtFastTraceMode,
    #[serde(default)]
    pub config_revision: u32,
    pub ultrawide: bool,
    pub vsync: VSyncMode,
    #[serde(default = "default_true")]
    pub allow_tearing: bool,
    pub hdr_max_nits: u32,
    pub mip_bias_x10: Option<i8>,
    /// Launcher window & style options.
    pub auto_minimize: bool,
    pub remember_window: bool,
    pub window_size: Option<[f32; 2]>,
    pub window_maximized: bool,
    pub sparkles_enabled: bool,
    pub accent_tint: AccentTint,
    /// Xbox-style achievement toast settings.
    #[serde(default = "default_true")]
    pub achievement_popups: bool,
    #[serde(default = "default_true")]
    pub achievement_sound: bool,
    #[serde(default)]
    pub achievement_pos: AchievementPosition,
    /// How the title is started (the same options the package's scripts read).
    pub start: StartOptions,
    /// The pipeline compiler's worker count: the runtime's own when unset.
    pub compile_threads: CompileThreads,
    /// The title's recording threads, when more than its five: the runtime's
    /// own (up to eight) when unset.
    pub record_threads: RecordThreads,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Language::default(),
            game_exe: None,
            console: Console::SeriesX,
            input: InputKind::default(),
            // 0: nothing applied yet. The real value is read from the driver.
            heap_mb: 0,
            ultimate_edition: false,
            vice_city_pack: false,
            discord: true,
            perf_visible: true,
            perf_scale: 100,
            perf_corner: PerfCorner::default(),
            perf_opacity: 92,
            menu_scale: 100,
            dualsense_mode: DualSenseMode::default(),
            ds_triggers: true,
            ds_trigger_strength: TriggerStrength::default(),
            ds_trigger_rumble: true,
            ds_haptics: true,
            haptics_gain_db: 8,
            ds_lightbar: LightbarMode::default(),
            ds_touchpad: TouchpadMode::default(),
            game_language: GameLanguage::default(),
            weather_fix: false,
            async_compute: AsyncComputeMode::default(),
            lazy_pipelines: false,
            kept_mips_mb: 0,
            dstorage_cache_gb: 0,
            dlss_preset: DlssPreset::default(),
            dlss_int8: DlssInt8Mode::Off,
            dlss_int8_fg: true,
            dlss_int8_dir: None,
            mfg_unlocker: false,
            mfg_unlocker_dll: None,
            xess_dir: None,
            gpu_dred: false,
            ray_tracing: RayTracingMode::default(),
            rt_fast_trace: RtFastTraceMode::default(),
            config_revision: CURRENT_CONFIG_REVISION,
            ultrawide: false,
            vsync: VSyncMode::default(),
            allow_tearing: true,
            hdr_max_nits: 0,
            mip_bias_x10: None,
            auto_minimize: false,
            remember_window: true,
            window_size: None,
            window_maximized: false,
            sparkles_enabled: true,
            accent_tint: AccentTint::default(),
            achievement_popups: true,
            achievement_sound: true,
            achievement_pos: AchievementPosition::default(),
            start: StartOptions::default(),
            compile_threads: CompileThreads::Auto,
            record_threads: RecordThreads::Auto,
        }
    }
}

/// How the title is started: frame rate, output size, upscaler and stream
/// budget, as `series-x.cmd` reads them from `options.ini`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StartOptions {
    pub fps: FpsCap,
    pub resolution: Resolution,
    pub upscaler: Upscaler,
    pub scale: UpscalerScale,
    /// The streamed-memory budget in MB: 0 keeps the title's own.
    pub stream_budget: u32,
}

impl Default for StartOptions {
    fn default() -> Self {
        StartOptions {
            fps: FpsCap::Title,
            resolution: Resolution::Title,
            upscaler: Upscaler::Title,
            scale: UpscalerScale::Auto,
            stream_budget: 0,
        }
    }
}

impl StartOptions {
    /// The classic quick settings, as presets.
    pub fn series_s(&mut self) {
        self.stream_budget = 2500;
    }

    pub fn series_x(&mut self) {
        self.stream_budget = 0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FpsCap {
    /// The title's own frame rate.
    Title,
    Fps30,
    Fps40,
    Fps60,
}

impl FpsCap {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            FpsCap::Title => tr(lang, "Padrão", "Default"),
            FpsCap::Fps30 => "30",
            FpsCap::Fps40 => "40",
            FpsCap::Fps60 => "60",
        }
    }

    /// The `RAFX_FRAME_RATE` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            FpsCap::Title => None,
            FpsCap::Fps30 => Some("30"),
            FpsCap::Fps40 => Some("40"),
            FpsCap::Fps60 => Some("60"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resolution {
    Title,
    P720,
    P800,
    P936,
    P1050,
    P1080,
    P1200,
    P1440,
    P1600,
    Uhd4k,
    P2400,
}

impl Resolution {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Resolution::Title => tr(lang, "Padrão", "Default"),
            Resolution::P720 => "720p",
            Resolution::P800 => "1280×800",
            Resolution::P936 => "936p",
            Resolution::P1050 => "1680×1050",
            Resolution::P1080 => "1080p",
            Resolution::P1200 => "1920×1200",
            Resolution::P1440 => "1440p",
            Resolution::P1600 => "2560×1600",
            Resolution::Uhd4k => "4K",
            Resolution::P2400 => "3840×2400",
        }
    }

    /// The `RAFX_RESOLUTION` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            Resolution::Title => None,
            Resolution::P720 => Some("1280x720"),
            Resolution::P800 => Some("1280x800"),
            Resolution::P936 => Some("1664x936"),
            Resolution::P1050 => Some("1680x1050"),
            Resolution::P1080 => Some("1920x1080"),
            Resolution::P1200 => Some("1920x1200"),
            Resolution::P1440 => Some("2560x1440"),
            Resolution::P1600 => Some("2560x1600"),
            Resolution::Uhd4k => Some("3840x2160"),
            Resolution::P2400 => Some("3840x2400"),
        }
    }

    pub const WIDESCREEN_16_9: [Self; 6] = [
        Self::Title,
        Self::P720,
        Self::P936,
        Self::P1080,
        Self::P1440,
        Self::Uhd4k,
    ];

    pub const WIDESCREEN_16_10: [Self; 5] = [
        Self::P800,
        Self::P1050,
        Self::P1200,
        Self::P1600,
        Self::P2400,
    ];

    pub fn is_16_10(self) -> bool {
        matches!(self, Self::P800 | Self::P1050 | Self::P1200 | Self::P1600 | Self::P2400)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Upscaler {
    Title,
    Off,
    Dlss,
    Fsr,
    #[serde(alias = "Ditto")]
    Xess,
}

impl Upscaler {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Upscaler::Title => tr(lang, "Padrão", "Default"),
            Upscaler::Off => tr(lang, "Desligado", "Off"),
            Upscaler::Dlss => "DLSS",
            Upscaler::Fsr => "FSR",
            Upscaler::Xess => "XeSS",
        }
    }

    /// The `RAFX_UPSCALER` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            Upscaler::Title => None,
            Upscaler::Off => Some("off"),
            Upscaler::Dlss => Some("dlss"),
            Upscaler::Fsr => Some("fsr"),
            Upscaler::Xess => Some("xess"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpscalerScale {
    Auto,
    Native,
    UltraQuality,
    Quality,
    Balanced,
    Performance,
    Ultra,
}

impl UpscalerScale {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            UpscalerScale::Auto => "Auto",
            UpscalerScale::Native => tr(lang, "Nativo", "Native"),
            UpscalerScale::UltraQuality => tr(lang, "Ultra qualidade", "Ultra quality"),
            UpscalerScale::Quality => tr(lang, "Qualidade", "Quality"),
            UpscalerScale::Balanced => tr(lang, "Equilibrado", "Balanced"),
            UpscalerScale::Performance => tr(lang, "Desempenho", "Performance"),
            UpscalerScale::Ultra => "Ultra",
        }
    }

    /// The `RAFX_UPSCALER_SCALE` value, if any (Auto leaves it to the runtime).
    pub fn value(self) -> Option<&'static str> {
        match self {
            UpscalerScale::Auto => None,
            UpscalerScale::Native => Some("native"),
            UpscalerScale::UltraQuality => Some("ultra quality"),
            UpscalerScale::Quality => Some("quality"),
            UpscalerScale::Balanced => Some("balanced"),
            UpscalerScale::Performance => Some("performance"),
            UpscalerScale::Ultra => Some("ultra performance"),
        }
    }
}

/// The pipeline compiler's worker count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompileThreads {
    Auto,
    Low,
    Medium,
    High,
    Max,
}

impl CompileThreads {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            CompileThreads::Auto => tr(lang, "Automático", "Auto"),
            CompileThreads::Low => tr(lang, "Econômico", "Low"),
            CompileThreads::Medium => tr(lang, "Equilibrado", "Balanced"),
            CompileThreads::High => tr(lang, "Alto", "High"),
            CompileThreads::Max => tr(lang, "Máximo", "Max"),
        }
    }

    /// The `RAFX_PRELOAD_THREADS` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            CompileThreads::Auto => None,
            CompileThreads::Low => Some("low"),
            CompileThreads::Medium => Some("medium"),
            CompileThreads::High => Some("high"),
            CompileThreads::Max => Some("max"),
        }
    }
}

/// The title's recording threads, when more than its five.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordThreads {
    Auto,
    Five,
    Six,
    Seven,
    Eight,
}

impl RecordThreads {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            RecordThreads::Auto => tr(lang, "Automático", "Auto"),
            RecordThreads::Five => "5",
            RecordThreads::Six => "6",
            RecordThreads::Seven => "7",
            RecordThreads::Eight => "8",
        }
    }

    /// The `RAFX_SUBRENDER_WORKERS` value, if any.
    pub fn value(self) -> Option<&'static str> {
        match self {
            RecordThreads::Auto => None,
            RecordThreads::Five => Some("5"),
            RecordThreads::Six => Some("6"),
            RecordThreads::Seven => Some("7"),
            RecordThreads::Eight => Some("8"),
        }
    }
}

/// GPUs at or below ~8.5 GiB need tighter `--stream-budget` ceilings to avoid
/// overflowing the ~6.4 GiB D3D12 local VRAM budget.
pub const LOW_VRAM_THRESHOLD_MB: u64 = 8704;

/// The stream budget presets, in MB (`0` keeps the title's own pool ceiling).
pub const STREAM_BUDGETS: [u32; 7] = [0, 1500, 1800, 2000, 2250, 2500, 3000];

/// Safe `--stream-budget` recommendation for `console` given detected `vram_mb`.
pub fn recommended_stream_budget(console: Console, vram_mb: u64) -> u32 {
    if vram_mb > 0 && vram_mb <= LOW_VRAM_THRESHOLD_MB {
        match console {
            Console::SeriesS => 1800,
            Console::SeriesX => 2250,
        }
    } else {
        match console {
            Console::SeriesS => 2500,
            Console::SeriesX => 0,
        }
    }
}

/// Returns a recommended safer `--stream-budget` when an ~8 GB card has an
/// unbounded (`0`) or aggressive (`>= 3000`) stream budget selected.
pub fn vram_budget_warning(console: Console, vram_mb: u64, stream_budget: u32) -> Option<u32> {
    if vram_mb > 0 && vram_mb <= LOW_VRAM_THRESHOLD_MB && (stream_budget == 0 || stream_budget >= 3000) {
        Some(recommended_stream_budget(console, vram_mb))
    } else {
        None
    }
}

/// The project's address, for the launcher's Discord presence and about card.
pub const REPO_URL: &str = "https://github.com/FaelSemW/Rafx-Nvidia";

/// The folder everything Rafx keeps for the user lives in.
pub fn base_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("RafxNvidiaBenchmark")
}

/// Current config migration revision (1 = `gpu_dred` defaults to `false`).
const CURRENT_CONFIG_REVISION: u32 = 1;

impl Settings {
    fn file() -> PathBuf {
        base_dir().join("launcher.json")
    }

    pub fn load() -> Settings {
        let mut loaded: Settings = std::fs::read_to_string(Self::file())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        if loaded.config_revision < CURRENT_CONFIG_REVISION {
            loaded.gpu_dred = false;
            loaded.config_revision = CURRENT_CONFIG_REVISION;
            loaded.save();
        }
        loaded
    }

    pub fn save(&self) {
        let file = Self::file();
        let _ = std::fs::create_dir_all(base_dir());
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(file, text);
        }
    }
}

/// The game folder: the exe's parent.
pub fn game_dir(exe: &Path) -> PathBuf {
    exe.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Title ID parsed from `MicrosoftGame.config` beside `game_exe`, or the default retail ID `7952987A`.
pub fn title_id_hex(game_exe: Option<&Path>) -> String {
    if let Some(exe) = game_exe
        && let Ok(xml) = std::fs::read_to_string(game_dir(exe).join("MicrosoftGame.config"))
        && let (Some(start), Some(end)) = (xml.find("<TitleId>"), xml.find("</TitleId>"))
    {
        let raw = xml[start + 9..end].trim();
        if let Ok(id) = u32::from_str_radix(raw, 16) {
            return format!("{id:08X}");
        }
    }
    "7952987A".to_owned()
}

/// Exact `settings.ini` path used by `rafx.exe` (`<data>/<TITLE_ID>/settings.ini`).
pub fn settings_ini_path(game_exe: Option<&Path>) -> PathBuf {
    base_dir().join("data").join(title_id_hex(game_exe)).join("settings.ini")
}

/// Canonical `bindings.ini` path (`%LOCALAPPDATA%\RafxNvidiaBenchmark\bindings.ini`),
/// seamlessly importing an existing `bindings.ini` from legacy folders on first read.
pub fn bindings_ini_path() -> PathBuf {
    let target = base_dir().join("bindings.ini");
    if !target.is_file() {
        let legacy = [
            base_dir().join("bin-nvidia").join("bindings.ini"),
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join("RafxVictory")
                .join("bindings.ini"),
        ];
        for cand in legacy {
            if cand.is_file()
                && let Ok(text) = std::fs::read_to_string(&cand)
            {
                let _ = std::fs::create_dir_all(base_dir());
                let _ = std::fs::write(&target, text);
                break;
            }
        }
    }
    target
}

#[cfg(test)]
mod tests {
    use super::{Language, Settings, Upscaler};

    #[test]
    fn launcher_language_defaults_to_auto_and_roundtrips_legacy() {
        let parsed: Settings = serde_json::from_str("{}").expect("default settings parse");
        assert_eq!(parsed.language, Language::Auto);
        assert!(parsed.allow_tearing);

        let def = Settings::default();
        assert!(!def.gpu_dred);
        assert_eq!(def.config_revision, super::CURRENT_CONFIG_REVISION);

        let pt_legacy: Settings =
            serde_json::from_str(r#"{"language":"Pt","start":{"upscaler":"Ditto"},"dlss_int8":true}"#).expect("legacy pt parse");
        assert_eq!(pt_legacy.language, Language::PtBr);
        assert_eq!(pt_legacy.start.upscaler, Upscaler::Xess);
        assert_eq!(pt_legacy.dlss_int8, super::DlssInt8Mode::AutoPrecision);

        let en_legacy: Settings =
            serde_json::from_str(r#"{"language":"En"}"#).expect("legacy en parse");
        assert_eq!(en_legacy.language, Language::En);

        let ja: Settings =
            serde_json::from_str(r#"{"language":"Ja"}"#).expect("ja settings parse");
        assert_eq!(ja.language, Language::Ja);
    }
}
