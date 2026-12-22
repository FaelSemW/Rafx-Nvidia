//! The launcher's state and the window around the screens.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke,
    pos2, vec2,
};

use crate::achievements::{AchievementFilter, InfoState, XboxPreviewToast};
use crate::i18n::{tf, tr};
use crate::ingame::{BindingsIni, InGameTab, SettingsIni};
use crate::kuromi::Kuromi;
use crate::runner::{RunKind, Runner};
use crate::saves::{CurrentSavesState, DiscoveredSource, ImportPreview};
use crate::screens::settings::SettingsTab;
use crate::settings::{self, Settings};
use crate::system::{self, SystemInfo};
use crate::updater::{CheckOutcome, ReleaseInfo, UpdaterEvent};
use crate::{achievements, game, saves, screens, theme, updater};

/// How many log lines the launcher keeps.
const LOG_LINES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    InGame,
    Info,
    Shaders,
    Saves,
    Settings,
}

impl Screen {
    pub fn label(self, lang: crate::settings::Language) -> &'static str {
        match self {
            Screen::Home => tr(lang, "Início", "Home"),
            Screen::InGame => "In Game",
            Screen::Info => tr(lang, "Informações", "Info"),
            Screen::Shaders => "Shaders",
            Screen::Saves => "Saves",
            Screen::Settings => tr(lang, "Ajustes", "Settings"),
        }
    }
}

pub enum GameState {
    None,
    Searching,
    Found(PathBuf),
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub until: Instant,
}

/// Where the last shader precompilation stands, kept after it ends so the
/// bar and the Kuromi do not jump back to zero.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CompileState {
    Idle,
    Running,
    Done,
    Failed,
}

/// Which GPU maker's settings the card shows.
pub struct RafxApp {
    pub screen: Screen,
    pub settings: Settings,
    pub system: SystemInfo,
    pub game: GameState,
    search: Option<Receiver<Option<PathBuf>>>,
    pub runner: Option<Runner>,
    pub logs: VecDeque<String>,
    pub kuromi: Kuromi,
    pub toast: Option<Toast>,
    pub cache_bytes: Option<u64>,
    cache_rx: Option<Receiver<u64>>,
    pub confirm_clear: bool,
    pub confirm_reset: bool,
    pub compile_state: CompileState,
    pub last_progress: crate::runner::Progress,
    discord: crate::discord::Discord,
    presence_start: u64,
    pub profile_rx: Option<Receiver<crate::runner::ProfileEvent>>,
    pub dep_rx: Option<Receiver<crate::deps::DepEvent>>,
    profile_asked: Option<u32>,
    /// The shader heap the NVIDIA driver gives the runtime now, in MiB, once read.
    pub heap_actual: Option<u32>,
    pub(crate) heap_rx: Option<Receiver<Option<u32>>>,
    /// The launcher asks for the recommended heap once a session, never in a loop.
    heap_auto_tried: bool,
    /// In-Game F10 pre-launch configurator state.
    pub settings_tab: SettingsTab,
    pub ingame_tab: InGameTab,
    pub ingame_search: String,
    pub ingame_modified_only: bool,
    pub settings_ini: SettingsIni,
    pub bindings_ini: BindingsIni,
    pub overlay_ini: crate::ingame::OverlayIni,
    pub rebind_capture: Option<String>,
    /// Save importer state.
    pub saves_state: CurrentSavesState,
    pub discovered_saves: Vec<DiscoveredSource>,
    pub save_preview: Option<ImportPreview>,
    pub keep_other_slots: bool,
    pub saves_scanning: bool,
    saves_loaded: bool,
    saves_rx: Option<Receiver<(CurrentSavesState, Vec<DiscoveredSource>)>>,
    /// GitHub auto-updater state.
    pub update_checking: bool,
    pub update_installing: bool,
    pub update_status_note: Option<String>,
    pub available_update: Option<ReleaseInfo>,
    update_rx: Option<Receiver<UpdaterEvent>>,
    /// Info & Xbox achievements screen state.
    pub info_state: InfoState,
    pub info_filter: AchievementFilter,
    pub info_search: String,
    pub xbox_preview: Option<XboxPreviewToast>,
    last_info_poll: Instant,
    pending_minimize: bool,
    pending_play_after_deps: bool,
}

impl RafxApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::bundle::ensure_runtime_async();
        let first_run = !settings::base_dir().join("launcher.json").exists();
        let mut settings = Settings::load();
        theme::set_appearance(settings.accent_tint, settings.sparkles_enabled);
        theme::install_fonts(&cc.egui_ctx, settings.language.needs_eager_system_fonts());
        theme::apply_style(&cc.egui_ctx);
        let system = system::detect();
        if first_run {
            // A card of 10 GB or less is the Series S profile's, as the docs say.
            settings.console = if system.vram_mb() > 0 && system.vram_mb() <= 10 * 1024 {
                settings::Console::SeriesS
            } else {
                settings::Console::SeriesX
            };
            let rec_budget = settings::recommended_stream_budget(settings.console, system.vram_mb());
            if rec_budget > 0 {
                settings.start.stream_budget = rec_budget;
            }
        }
        let game = match &settings.game_exe {
            Some(exe) if exe.is_file() && system::is_game_exe(exe) => GameState::Found(exe.clone()),
            _ => GameState::None,
        };
        let game_exe_ref = match &game {
            GameState::Found(p) => Some(p.as_path()),
            _ => None,
        };
        let settings_ini = SettingsIni::load(game_exe_ref);
        let bindings_ini = BindingsIni::load();
        let overlay_ini = crate::ingame::OverlayIni::load(&settings_ini.path, &settings);
        let saves_state = saves::empty_state(game_exe_ref);
        let info_state = achievements::load_info_state(game_exe_ref);
        let mut app = RafxApp {
            screen: Screen::Home,
            settings,
            system,
            game,
            search: None,
            runner: None,
            logs: VecDeque::new(),
            kuromi: Kuromi::new(&cc.egui_ctx),
            toast: None,
            cache_bytes: None,
            cache_rx: None,
            confirm_clear: false,
            confirm_reset: false,
            compile_state: CompileState::Idle,
            last_progress: crate::runner::Progress::default(),
            discord: crate::discord::Discord::start(),
            presence_start: crate::discord::unix_ms(),
            profile_rx: None,
            dep_rx: None,
            profile_asked: None,
            heap_actual: None,
            heap_rx: None,
            heap_auto_tried: false,
            settings_tab: SettingsTab::default(),
            ingame_tab: InGameTab::Display,
            ingame_search: String::new(),
            ingame_modified_only: false,
            settings_ini,
            bindings_ini,
            overlay_ini,
            rebind_capture: None,
            saves_state,
            discovered_saves: Vec::new(),
            save_preview: None,
            keep_other_slots: true,
            saves_scanning: false,
            saves_loaded: false,
            saves_rx: None,
            update_checking: false,
            update_installing: false,
            update_status_note: None,
            available_update: None,
            update_rx: None,
            info_state,
            info_filter: AchievementFilter::All,
            info_search: String::new(),
            xbox_preview: None,
            last_info_poll: Instant::now(),
            pending_minimize: false,
            pending_play_after_deps: false,
        };
        if app.system.vendor() == system::Vendor::Nvidia {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::runner::nv_heap_status());
            });
            app.heap_rx = Some(rx);
        }
        if app.game_path().is_none() {
            app.start_search();
        }
        app.reconcile_startup_configs();
        app.measure_cache();
        app.refresh_saves();
        app.refresh_discord();
        app.check_for_updates();
        // A screen can be asked for from outside (a shortcut, or a capture).
        app.screen = match std::env::var("RAFX_LAUNCHER_SCREEN").as_deref() {
            Ok("ingame") => Screen::InGame,
            Ok("info") => Screen::Info,
            Ok("shaders") => Screen::Shaders,
            Ok("saves") => Screen::Saves,
            Ok("settings") => Screen::Settings,
            _ => Screen::Home,
        };
        app
    }

    pub fn refresh_info(&mut self) {
        let exe = self.game_path().map(PathBuf::as_path);
        self.info_state = achievements::load_info_state(exe);
        self.last_info_poll = Instant::now();
    }

    pub fn reload_ingame_configs(&mut self) {
        let exe = self.game_path().map(PathBuf::as_path);
        self.settings_ini = SettingsIni::load(exe);
        self.bindings_ini = BindingsIni::load();
        self.overlay_ini = crate::ingame::OverlayIni::load(&self.settings_ini.path, &self.settings);
        self.sync_ini_to_launcher();
    }

    /// Reconciles Launcher (`Home`/`Settings`) with on-disk INIs at startup without clobbering
    /// customized `settings.ini` or `overlay.ini` choices from F10.
    pub fn reconcile_startup_configs(&mut self) {
        let mut settings_dirty = false;
        if let Some(fps) = crate::ingame::fps_cap_from_ini(self.settings_ini.get("frame_rate")) {
            if self.settings_ini.is_modified("frame_rate") {
                if self.settings.start.fps != fps {
                    self.settings.start.fps = fps;
                    settings_dirty = true;
                }
            } else if self.settings.start.fps != settings::FpsCap::Title {
                self.settings_ini.set(
                    "frame_rate",
                    crate::ingame::fps_cap_to_ini(self.settings.start.fps),
                    crate::ingame::IniSection::Picture,
                );
            }
        }
        if let Some(up) = crate::ingame::upscaler_from_ini(self.settings_ini.get("upscaler")) {
            if self.settings_ini.is_modified("upscaler") {
                if self.settings.start.upscaler != up {
                    self.settings.start.upscaler = up;
                    settings_dirty = true;
                }
            } else if self.settings.start.upscaler != settings::Upscaler::Title {
                self.settings_ini.set(
                    "upscaler",
                    crate::ingame::upscaler_to_ini(self.settings.start.upscaler),
                    crate::ingame::IniSection::Picture,
                );
            }
        }
        if let Some(sc) = crate::ingame::scale_from_ini(self.settings_ini.get("upscaler_mode")) {
            if self.settings_ini.is_modified("upscaler_mode") {
                if self.settings.start.scale != sc {
                    self.settings.start.scale = sc;
                    settings_dirty = true;
                }
            } else if self.settings.start.scale != settings::UpscalerScale::Auto {
                self.settings_ini.set(
                    "upscaler_mode",
                    crate::ingame::scale_to_ini(self.settings.start.scale),
                    crate::ingame::IniSection::Picture,
                );
            }
        }
        if self.settings_ini.is_modified("panel_scale")
            && let Ok(ps) = self.settings_ini.get("panel_scale").trim_end_matches('%').trim().parse::<u32>()
            && (50..=175).contains(&ps)
            && self.settings.perf_scale != ps
        {
            self.settings.perf_scale = ps;
            settings_dirty = true;
        }
        let ini_prompts = self.bindings_ini.get_str("Prompts", "auto").to_owned();
        if self.bindings_ini.path.is_file() && !ini_prompts.eq_ignore_ascii_case("auto") {
            let inp = crate::ingame::input_from_prompts(&ini_prompts, self.settings.input);
            if self.settings.input != inp {
                self.settings.input = inp;
                settings_dirty = true;
            }
        } else if self.settings.input != settings::InputKind::Auto {
            self.bindings_ini.set("Prompts", self.settings.input.prompts());
        }
        if self.overlay_ini.exists {
            if self.settings.perf_corner != self.overlay_ini.corner {
                self.settings.perf_corner = self.overlay_ini.corner;
                settings_dirty = true;
            }
            if self.settings.menu_scale != self.overlay_ini.menu_scale {
                self.settings.menu_scale = self.overlay_ini.menu_scale;
                settings_dirty = true;
            }
            if self.settings.perf_opacity != self.overlay_ini.overlay_opacity {
                self.settings.perf_opacity = self.overlay_ini.overlay_opacity;
                settings_dirty = true;
            }
        }
        if settings_dirty {
            self.settings.save();
        }
        if self.settings_ini.dirty && self.settings_ini.path.is_file() {
            let _ = self.settings_ini.save();
        }
        if self.bindings_ini.dirty && self.bindings_ini.path.is_file() {
            let _ = self.bindings_ini.save();
        }
    }

    pub fn sync_start_to_ini(&mut self) {
        crate::ingame::sync_launcher_to_inis(
            &self.settings,
            &mut self.settings_ini,
            &mut self.bindings_ini,
            &mut self.overlay_ini,
        );
        if self.settings_ini.dirty {
            let _ = self.settings_ini.save();
        }
        if self.bindings_ini.dirty {
            let _ = self.bindings_ini.save();
        }
        let _ = self.overlay_ini.save();
    }

    pub fn sync_ini_to_launcher(&mut self) {
        if crate::ingame::sync_inis_to_launcher(
            &self.settings_ini,
            &self.bindings_ini,
            &self.overlay_ini,
            &mut self.settings,
        ) {
            self.settings.save();
        }
    }

    pub fn refresh_saves(&mut self) {
        if self.saves_rx.is_some() {
            return;
        }
        let exe = self.game_path().cloned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.saves_scanning = true;
        self.saves_rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("rafx-saves-scan".into())
            .spawn(move || {
                let exe_ref = exe.as_deref();
                let tid = settings::title_id_hex(exe_ref);
                let state = saves::read_current_state(exe_ref);
                let sources = saves::discover_sources(&tid);
                let _ = tx.send((state, sources));
            });
    }

    pub fn check_for_updates(&mut self) {
        if self.update_checking || self.update_installing {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_checking = true;
        self.update_rx = Some(rx);
        updater::check_now(tx);
    }

    pub fn start_update_install(&mut self, release: ReleaseInfo) {
        if self.update_installing {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.update_installing = true;
        self.update_rx = Some(rx);
        updater::install_update(release, tx);
    }

    pub fn create_desktop_shortcut(&mut self) {
        let lang = self.settings.language;
        let Ok(exe) = std::env::current_exe() else {
            self.notify(tr(lang, "Não localizei o executável.", "Could not locate launcher exe."), true);
            return;
        };
        let exe_str = exe.display().to_string().replace('\'', "''");
        let work_str = exe
            .parent()
            .map(|p| p.display().to_string().replace('\'', "''"))
            .unwrap_or_default();
        let ps = format!(
            "$w = New-Object -ComObject WScript.Shell; \
             $s = $w.CreateShortcut(\"$env:USERPROFILE\\Desktop\\Rafx.lnk\"); \
             $s.TargetPath = '{exe_str}'; \
             $s.WorkingDirectory = '{work_str}'; \
             $s.IconLocation = '{exe_str},0'; \
             $s.Save()"
        );
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.status() {
            Ok(st) if st.success() => self.notify(
                tr(lang, "Atalho criado na Área de Trabalho.", "Desktop shortcut created."),
                false,
            ),
            Ok(_) | Err(_) => self.notify(
                tr(lang, "Não consegui criar o atalho.", "Could not create desktop shortcut."),
                true,
            ),
        }
    }

    pub fn game_path(&self) -> Option<&PathBuf> {
        match &self.game {
            GameState::Found(path) => Some(path),
            _ => None,
        }
    }

    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            error,
            until: Instant::now() + Duration::from_secs(5),
        });
    }

    pub fn push_log(&mut self, line: String) {
        self.logs.push_back(strip_ansi(&line));
        while self.logs.len() > LOG_LINES {
            self.logs.pop_front();
        }
    }

    pub fn set_game(&mut self, path: PathBuf) {
        self.settings.game_exe = Some(path.clone());
        self.settings.save();
        self.game = GameState::Found(path);
        self.reload_ingame_configs();
        self.refresh_saves();
        self.refresh_info();
    }

    pub fn start_search(&mut self) {
        if self.search.is_some() {
            return;
        }
        self.game = GameState::Searching;
        self.search = Some(game::spawn_search());
    }

    pub fn pick_game(&mut self) {
        let lang = self.settings.language;
        if let Some(path) = rfd::FileDialog::new()
            .set_title(tr(lang, "Escolha o game_scarlett_master.exe", "Select game_scarlett_master.exe"))
            .add_filter(tr(lang, "Executável do jogo", "Game executable"), &["exe"])
            .pick_file()
        {
            if system::is_game_exe(&path) {
                self.set_game(path);
                self.notify(tr(lang, "Jogo configurado.", "Game configured."), false);
            } else {
                self.notify(
                    tr(
                        lang,
                        "Esse arquivo não é o game_scarlett_master.exe.",
                        "That file is not game_scarlett_master.exe.",
                    ),
                    true,
                );
            }
        }
    }

    pub fn start_play(&mut self) {
        if self.runner.is_some() {
            return;
        }
        let Some(game) = self.game_path().cloned() else { return };
        let lang = self.settings.language;
        let needs_xess = self.settings.start.upscaler == crate::settings::Upscaler::Xess
            || self.settings_ini.get("upscaler").eq_ignore_ascii_case("xess")
            || self.settings_ini.get("frame_generator").eq_ignore_ascii_case("xess");
        if needs_xess && !crate::deps::xess_present(self.settings.xess_dir.as_deref()) {
            self.pending_play_after_deps = true;
            if self.dep_rx.is_none() {
                self.download_xess();
                self.notify(
                    tr(
                        lang,
                        "Baixando Intel XeSS v3.0.2 automaticamente antes de abrir...",
                        "Downloading Intel XeSS v3.0.2 automatically before launch...",
                    ),
                    false,
                );
            }
            return;
        }
        if self.settings.mfg_unlocker
            && crate::deps::mfg_unlocker_path(self.settings.mfg_unlocker_dll.as_deref()).is_none()
        {
            self.push_log(
                tr(
                    lang,
                    "[rafx] aviso: MFG Unlocker está ativado sem DLL selecionada; ignorado.",
                    "[rafx] warning: MFG Unlocker enabled without a valid DLL path; skipped.",
                )
                .to_owned(),
            );
        }
        if self.settings.dlss_int8 != crate::settings::DlssInt8Mode::Off
            && crate::deps::dlss_int8_dir(self.settings.dlss_int8_dir.as_deref()).is_none()
        {
            self.push_log(
                tr(
                    lang,
                    "[rafx] aviso: DLSS INT8 ativado sem dlssg_sm86.dll encontrado.",
                    "[rafx] warning: DLSS INT8 enabled without dlssg_sm86.dll found.",
                )
                .to_owned(),
            );
        }
        self.sync_start_to_ini();
        match Runner::play(&game, &self.settings) {
            Ok(runner) => {
                self.push_log(tf(
                    lang,
                    "[rafx] launching with {0} profile.",
                    &[self.settings.input.label(lang)],
                ));
                self.runner = Some(runner);
                self.refresh_discord();
                if self.settings.auto_minimize {
                    self.pending_minimize = true;
                }
            }
            Err(e) => self.notify(
                format!("{}: {e}", tr(lang, "Não consegui abrir o jogo", "Failed to launch game")),
                true,
            ),
        }
    }

    pub fn start_precompile(&mut self) {
        if self.runner.is_some() {
            return;
        }
        let Some(game) = self.game_path().cloned() else { return };
        let lang = self.settings.language;
        match Runner::precompile(&game, &self.settings) {
            Ok(runner) => {
                self.push_log(
                    tr(lang, "[rafx] pré-compilando shaders...", "[rafx] precompiling shaders...").to_owned(),
                );
                self.runner = Some(runner);
                self.compile_state = CompileState::Running;
                self.last_progress = crate::runner::Progress::default();
                self.screen = Screen::Shaders;
                self.refresh_discord();
            }
            Err(e) => self.notify(
                format!("{}: {e}", tr(lang, "Não consegui pré-compilar", "Failed to precompile")),
                true,
            ),
        }
    }

    pub fn cancel_run(&mut self) {
        let lang = self.settings.language;
        if let Some(runner) = &mut self.runner {
            runner.kill();
            if runner.kind == RunKind::Precompile {
                self.compile_state = CompileState::Idle;
            }
            self.push_log(tr(lang, "[rafx] cancelado.", "[rafx] cancelled.").to_owned());
        }
        self.refresh_discord();
    }

    /// Tells Discord what the launcher is doing, if the user asked for it.
    pub fn refresh_discord(&mut self) {
        if !self.settings.discord {
            self.discord.clear();
            return;
        }
        let lang = self.settings.language;
        let doing = match self.compile_state {
            CompileState::Running => tr(lang, "Pré-compilando shaders", "Precompiling shaders"),
            _ if self.runner.is_some() => tr(lang, "Jogando", "Playing"),
            _ => "Rafx",
        };
        self.discord.set(crate::discord::Activity {
            details: doing.to_owned(),
            state: "RAFx NVIDIA".to_owned(),
            image: "kuromi".to_owned(),
            image_text: "Rafx".to_owned(),
            button_label: tr(lang, "Baixar no GitHub", "Download on GitHub").to_owned(),
            button_url: crate::settings::REPO_URL.to_owned(),
            start_ms: self.presence_start,
        });
    }

    pub fn nv_profile(&mut self, heap_mb: u32) {
        let lang = self.settings.language;
        if self.profile_rx.is_some() {
            self.notify(
                tr(
                    lang,
                    "Já tem um pedido de perfil NVIDIA em andamento.",
                    "An NVIDIA profile request is already running.",
                ),
                true,
            );
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.profile_rx = Some(rx);
        self.heap_rx = None;
        self.profile_asked = Some(heap_mb);
        crate::runner::nv_profile(heap_mb, lang, tx);
        let heap_s = heap_mb.to_string();
        self.notify(
            tf(lang, "Requesting administrator permission for {0} MB...", &[&heap_s]),
            false,
        );
    }

    /// Fetches AMD's FidelityFX files for FSR (from AMD's GitHub) in a thread.
    pub fn download_fsr(&mut self) {
        if self.dep_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.dep_rx = Some(rx);
        crate::deps::download_fsr(self.settings.language, tx);
    }

    /// Fetches the DLSS files (from NVIDIA's GitHub) in a thread.
    pub fn download_dlss(&mut self) {
        if self.dep_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.dep_rx = Some(rx);
        crate::deps::download_dlss(self.settings.language, tx);
    }

    /// Fetches verified Intel XeSS SDK 3.0.2 files from GitHub in a thread.
    pub fn download_xess(&mut self) {
        if self.dep_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.dep_rx = Some(rx);
        crate::deps::download_xess(self.settings.language, tx);
    }

    pub fn measure_cache(&mut self) {
        if self.cache_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(folder_size(&settings::base_dir()));
        });
        self.cache_rx = Some(rx);
    }

    pub fn clear_cache(&mut self) {
        let base = settings::base_dir();
        let lang = self.settings.language;
        let mut removed = false;
        for sub in ["cache"] {
            removed |= std::fs::remove_dir_all(base.join(sub)).is_ok();
        }
        self.push_log(if removed {
            tr(
                lang,
                "[rafx] cache apagado; os shaders serão compilados de novo na próxima vez.",
                "[rafx] cache cleared; shaders will recompile next launch.",
            )
            .to_owned()
        } else {
            tr(
                lang,
                "[rafx] não havia cache para apagar.",
                "[rafx] no cache found to clear.",
            )
            .to_owned()
        });
        self.measure_cache();
        self.confirm_clear = false;
    }

    /// Deletes the title's settings file: the F10 values go back to the
    /// title's own defaults (saves are untouched).
    pub fn reset_game_settings(&mut self) {
        let lang = self.settings.language;
        let mut removed = 0;
        if let Ok(entries) = std::fs::read_dir(settings::base_dir().join("data")) {
            for entry in entries.flatten() {
                if std::fs::remove_file(entry.path().join("settings.ini")).is_ok() {
                    removed += 1;
                }
            }
        }
        self.push_log(if removed > 0 {
            tr(
                lang,
                "[rafx] configurações do jogo restauradas ao padrão; abra o jogo de novo.",
                "[rafx] game settings reset to defaults; relaunch the game.",
            )
            .to_owned()
        } else {
            tr(
                lang,
                "[rafx] não havia configurações do jogo para restaurar.",
                "[rafx] no game settings found to reset.",
            )
            .to_owned()
        });
        self.reload_ingame_configs();
        self.confirm_reset = false;
    }

    pub fn open_folder(&self, path: &Path) {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer").arg(path).spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = path;
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        let lang = self.settings.language;
        self.kuromi.poll(ctx);
        if let Some(rx) = &self.saves_rx {
            match rx.try_recv() {
                Ok((state, sources)) => {
                    self.saves_state = state;
                    self.discovered_saves = sources;
                    self.saves_scanning = false;
                    self.saves_loaded = true;
                    self.saves_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(80));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.saves_scanning = false;
                    self.saves_rx = None;
                }
            }
        }
        if let Some(rx) = &self.search {
            if let Ok(result) = rx.try_recv() {
                self.search = None;
                match result {
                    Some(path) => {
                        self.set_game(path);
                        self.notify(tr(lang, "Achei o jogo sozinho!", "Found the game automatically!"), false);
                    }
                    None => {
                        if matches!(self.game, GameState::Searching) {
                            self.game = GameState::None;
                        }
                        self.notify(
                            tr(
                                lang,
                                "Não achei o jogo nas unidades. Aponte a pasta manualmente.",
                                "Could not find the game on your drives. Select the folder manually.",
                            ),
                            true,
                        );
                    }
                }
            }
        }
        if let Some(rx) = &self.cache_rx {
            if let Ok(size) = rx.try_recv() {
                self.cache_bytes = Some(size);
                self.cache_rx = None;
            }
        }
        if let Some(rx) = &self.heap_rx {
            match rx.try_recv() {
                Ok(read) => {
                    self.heap_rx = None;
                    self.heap_actual = read;
                    // Below what the card needs: ask for it once (one administrator
                    // prompt); it takes effect the next time the game opens.
                    let wanted = crate::runner::recommended_heap_mb(self.system.vram_mb());
                    if read.is_some_and(|mb| mb < wanted) && !self.heap_auto_tried && self.profile_rx.is_none() {
                        self.heap_auto_tried = true;
                        let current = read.unwrap_or(0);
                        let cur_s = current.to_string();
                        let want_s = wanted.to_string();
                        self.push_log(tf(
                            lang,
                            "[rafx] NVIDIA shader heap at {0} MB; setting to {1} MB.",
                            &[&cur_s, &want_s],
                        ));
                        self.nv_profile(wanted);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.heap_rx = None,
            }
        }
        if let Some(rx) = &self.profile_rx {
            match rx.try_recv() {
                Ok(event) => {
                    self.profile_rx = None;
                    let asked = self.profile_asked.take().unwrap_or(0);
                    match event {
                        crate::runner::ProfileEvent::Done(0) => {
                            self.settings.heap_mb = asked;
                            self.heap_actual = Some(asked);
                            self.settings.save();
                            let asked_s = asked.to_string();
                            self.notify(
                                tf(lang, "NVIDIA profile applied ({0} MB).", &[&asked_s]),
                                false,
                            );
                        }
                        crate::runner::ProfileEvent::Done(code) => {
                            let code_s = code.to_string();
                            self.notify(
                                tf(
                                    lang,
                                    "NVIDIA profile failed (code {0}). Try running as administrator.",
                                    &[&code_s],
                                ),
                                true,
                            );
                        }
                        crate::runner::ProfileEvent::Cancelled => self.notify(
                            tr(lang, "Pedido de administrador cancelado.", "Administrator prompt cancelled."),
                            true,
                        ),
                        crate::runner::ProfileEvent::Failed(e) => self.notify(e, true),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.profile_rx = None,
            }
        }
        let mut dep_event = None;
        if let Some(rx) = &self.dep_rx {
            match rx.try_recv() {
                Ok(ev) => dep_event = Some(ev),
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(250)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.dep_rx = None,
            }
        }
        if let Some(ev) = dep_event {
            match ev {
                crate::deps::DepEvent::Line(line) => {
                    self.push_log(format!("[deps] {line}"));
                }
                crate::deps::DepEvent::Done { line, error } => {
                    self.push_log(format!("[deps] {line}"));
                    self.dep_rx = None;
                    let resume_play = std::mem::take(&mut self.pending_play_after_deps);
                    self.notify(
                        if error {
                            tr(lang, "Download falhou; veja os logs.", "Download failed; check the logs.")
                        } else {
                            tr(lang, "Download terminou; veja os logs.", "Download finished; check the logs.")
                        },
                        error,
                    );
                    if resume_play && !error {
                        self.start_play();
                    }
                }
            }
        }
        let mut polled = None;
        if let Some(runner) = &mut self.runner {
            let kind = runner.kind;
            let (lines, exit) = runner.poll();
            self.last_progress = runner.progress;
            polled = Some((kind, lines, exit));
        }
        if let Some((kind, lines, exit)) = polled {
            for line in lines {
                self.push_log(line);
            }
            if let Some(code) = exit {
                self.runner = None;
                self.measure_cache();
                self.refresh_discord();
                self.reload_ingame_configs();
                self.refresh_saves();
                self.refresh_info();
                match (kind, code) {
                    (RunKind::Precompile, 0) => {
                        self.compile_state = CompileState::Done;
                        self.notify(
                            tr(
                                lang,
                                "Shaders compilados e guardados no cache.",
                                "Shaders compiled and saved to cache.",
                            ),
                            false,
                        );
                    }
                    (RunKind::Precompile, code) => {
                        self.compile_state = CompileState::Failed;
                        let code_s = code.to_string();
                        self.notify(
                            tf(lang, "Precompilation finished with code {0}.", &[&code_s]),
                            true,
                        );
                    }
                    (RunKind::Play, code) => {
                        let code_s = code.to_string();
                        self.push_log(tf(lang, "[rafx] game exited (code {0}).", &[&code_s]));
                    }
                }
            }
        }
        let mut update_events = Vec::new();
        if let Some(rx) = &self.update_rx {
            while let Ok(ev) = rx.try_recv() {
                update_events.push(ev);
            }
        }
        if !update_events.is_empty() {
            let mut finished = false;
            for ev in update_events {
                match ev {
                    UpdaterEvent::CheckDone(Ok(CheckOutcome::NoReleasesYet)) => {
                        self.update_checking = false;
                        self.available_update = None;
                        self.update_status_note = Some(
                            tr(lang, "Nenhuma release publicada no GitHub ainda.", "No releases published on GitHub yet.")
                                .to_owned(),
                        );
                        finished = true;
                    }
                    UpdaterEvent::CheckDone(Ok(CheckOutcome::UpToDate { latest_version, .. })) => {
                        self.update_checking = false;
                        self.available_update = None;
                        self.update_status_note = Some(format!(
                            "{} (v{latest_version})",
                            tr(lang, "Você já está na versão mais recente", "Up to date")
                        ));
                        finished = true;
                    }
                    UpdaterEvent::CheckDone(Ok(CheckOutcome::Available(rel))) => {
                        self.update_checking = false;
                        self.update_status_note = Some(format!(
                            "{}: v{}",
                            tr(lang, "Nova atualização disponível", "New update available"),
                            rel.version
                        ));
                        self.available_update = Some(rel);
                        finished = true;
                    }
                    UpdaterEvent::CheckDone(Err(err)) => {
                        self.update_checking = false;
                        self.update_status_note = Some(err);
                        finished = true;
                    }
                    UpdaterEvent::Progress(msg) => {
                        self.update_status_note = Some(msg);
                    }
                    UpdaterEvent::InstallDone { .. } => {
                        self.update_installing = false;
                        finished = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    UpdaterEvent::InstallError(err) => {
                        self.update_installing = false;
                        self.update_status_note = Some(err.clone());
                        self.notify(err, true);
                        finished = true;
                    }
                }
            }
            if finished {
                self.update_rx = None;
            }
        }
        if self.update_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if self.runner.is_some() || self.search.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if self.runner.is_some()
            && self.screen == Screen::Info
            && self.last_info_poll.elapsed() >= Duration::from_secs(2)
        {
            self.refresh_info();
        }
        if self.xbox_preview.is_some() {
            if self
                .xbox_preview
                .as_ref()
                .is_some_and(|p| p.started.elapsed() >= p.duration)
            {
                self.xbox_preview = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        if let Some(toast) = &self.toast {
            if Instant::now() > toast.until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    fn titlebar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
            theme::paint_image(ui, rect, self.kuromi.texture(false));
            ui.label(RichText::new("Rafx").font(theme::display(20.0)).color(theme::PINK));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if window_button(ui, WinButton::Close).clicked() {
                    if self.runner.is_some() {
                        self.cancel_run();
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if window_button(ui, WinButton::Maximize).clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                if window_button(ui, WinButton::Minimize).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }

                let drag_width = ui.available_width().max(0.0);
                let (_, drag) = ui.allocate_exact_size(vec2(drag_width, 28.0), Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
            theme::paint_image(ui, rect, self.kuromi.texture(false));
            ui.vertical(|ui| {
                ui.label(RichText::new("Rafx").font(theme::display(26.0)).color(theme::TEXT));
                ui.label(RichText::new(concat!("v", env!("CARGO_PKG_VERSION"))).size(10.0).color(theme::MUTED));
            });
        });
        ui.add_space(30.0);
        for screen in [
            Screen::Home,
            Screen::InGame,
            Screen::Info,
            Screen::Shaders,
            Screen::Saves,
            Screen::Settings,
        ] {
            if self.nav_item(ui, screen).clicked() {
                self.screen = screen;
                if screen == Screen::Saves && !self.saves_loaded && !self.saves_scanning {
                    self.refresh_saves();
                } else if screen == Screen::Info {
                    self.refresh_info();
                } else if matches!(screen, Screen::Home | Screen::InGame | Screen::Settings)
                    && self.runner.is_none()
                {
                    self.reload_ingame_configs();
                }
            }
            ui.add_space(4.0);
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(16.0);
            ui.label(
                RichText::new(concat!("Rafx ", env!("CARGO_PKG_VERSION")))
                    .size(10.5)
                    .color(theme::FAINT),
            );
        });
    }

    fn nav_item(&self, ui: &mut egui::Ui, screen: Screen) -> egui::Response {
        let selected = self.screen == screen;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let painter = ui.painter();
        if selected {
            let acc = theme::accent();
            painter.rect_filled(rect, CornerRadius::same(11), theme::alpha(acc, 24));
            painter.rect_stroke(
                rect,
                CornerRadius::same(11),
                Stroke::new(1.0, theme::alpha(acc, 70)),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(11), theme::alpha(theme::PURPLE_DEEP, 60));
        }
        let color = if selected { theme::accent() } else { theme::MUTED };
        theme::star(painter, pos2(rect.left() + 20.0, rect.center().y), 5.0, color);
        painter.text(
            pos2(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            screen.label(self.settings.language),
            theme::body(14.0),
            color,
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        response
    }
}

impl eframe::App for RafxApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::paint_backdrop(ui);
        if std::mem::take(&mut self.pending_minimize) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        self.poll_background(&ctx);

        if self.settings.remember_window {
            let (inner_size, maximized) = ctx.input(|i| {
                (
                    i.viewport().inner_rect.map(|r| [r.width(), r.height()]),
                    i.viewport().maximized.unwrap_or(false),
                )
            });
            let mut dirty_win = false;
            if let Some(sz) = inner_size {
                if !maximized && sz[0] >= 980.0 && sz[1] >= 640.0
                    && self.settings.window_size.is_none_or(|prev| {
                        (prev[0] - sz[0]).abs() > 4.0 || (prev[1] - sz[1]).abs() > 4.0
                    })
                {
                    self.settings.window_size = Some(sz);
                    dirty_win = true;
                }
            }
            if self.settings.window_maximized != maximized {
                self.settings.window_maximized = maximized;
                dirty_win = true;
            }
            if dirty_win {
                self.settings.save();
            }
        }

        egui::Panel::top("titlebar")
            .exact_size(44.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin { left: 14, right: 14, top: 8, bottom: 4 }),
            )
            .show(ui, |ui| self.titlebar(ui));

        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(198.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin { left: 14, right: 10, top: 0, bottom: 0 }),
            )
            .show(ui, |ui| self.sidebar(ui));

        egui::Panel::bottom("actions")
            .exact_size(64.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin { left: 16, right: 20, top: 10, bottom: 10 }),
            )
            .show(ui, |ui| screens::bottom_bar(self, ui));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin {
                    left: 4,
                    right: 18,
                    top: 10,
                    bottom: 4,
                }),
            )
            .show(ui, |ui| match self.screen {
                Screen::Home => screens::home::show(self, ui),
                Screen::InGame => screens::ingame::show(self, ui),
                Screen::Info => screens::info::show(self, ui),
                Screen::Shaders => screens::shaders::show(self, ui),
                Screen::Saves => screens::saves::show(self, ui),
                Screen::Settings => screens::settings::show(self, ui),
            });

        let lang = self.settings.language;
        if self.confirm_clear {
            let mut open = true;
            egui::Window::new(tr(lang, "Apagar o cache?", "Clear shader cache?"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Os shaders compilados serão perdidos e compilados de novo depois.",
                            "Compiled shaders will be deleted and recompiled later.",
                        ))
                        .size(13.0)
                        .color(theme::MUTED),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if theme::pill(ui, tr(lang, "Apagar", "Clear"), true).clicked() {
                            self.clear_cache();
                        }
                        if theme::pill(ui, tr(lang, "Cancelar", "Cancel"), false).clicked() {
                            self.confirm_clear = false;
                        }
                    });
                });
            if !open {
                self.confirm_clear = false;
            }
        }

        if self.confirm_reset {
            let mut open = true;
            egui::Window::new(tr(
                lang,
                "Restaurar as configurações do jogo?",
                "Reset game settings?",
            ))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(&ctx, |ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "As opções do F10 voltam ao padrão do jogo (as texturas de personagens voltam para ultra). Saves e cache não são tocados.",
                        "F10 options return to game defaults (character textures revert to ultra). Saves and cache are untouched.",
                    ))
                    .size(13.0)
                    .color(theme::MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if theme::pill(ui, tr(lang, "Restaurar", "Reset"), true).clicked() {
                        self.reset_game_settings();
                    }
                    if theme::pill(ui, tr(lang, "Cancelar", "Cancel"), false).clicked() {
                        self.confirm_reset = false;
                    }
                });
            });
            if !open {
                self.confirm_reset = false;
            }
        }

        self.toast(&ctx);
        self.xbox_preview_overlay(&ctx);

        // Subtle 1px frame outline when not maximized so borderless window edges stay crisp.
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !maximized {
            let outline_rect = ctx.content_rect().shrink(0.5);
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("window_frame_outline")))
                .rect_stroke(
                    outline_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, theme::alpha(theme::BORDER, 150)),
                    egui::StrokeKind::Inside,
                );
        }
    }
}

impl RafxApp {
    fn toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        let color = if toast.error { theme::ROSE } else { theme::MINT };
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -86.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::CARD_TOP)
                    .stroke(Stroke::new(1.0, theme::alpha(color, 110)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(16, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 4.0, color);
                            ui.label(RichText::new(&toast.text).size(12.5).color(theme::TEXT));
                        });
                    });
            });
    }

    fn xbox_preview_overlay(&self, ctx: &egui::Context) {
        let Some(p) = &self.xbox_preview else { return };
        let elapsed = p.started.elapsed().as_secs_f32();
        let total = p.duration.as_secs_f32().max(0.5);
        let alpha = if elapsed < 0.30 {
            let t = (elapsed / 0.30).clamp(0.0, 1.0);
            1.0 - (1.0 - t).powi(3)
        } else if elapsed > total - 0.40 {
            ((total - elapsed) / 0.40).clamp(0.0, 1.0).powi(2)
        } else {
            1.0
        };
        let a = (alpha * 245.0).round() as u8;
        let bg = Color32::from_rgba_unmultiplied(0x10, 0x17, 0x13, a);
        let ring = Color32::from_rgba_unmultiplied(0x10, 0x7c, 0x10, a);
        let rim = if p.is_platinum {
            Color32::from_rgba_unmultiplied(0xf3, 0xc8, 0x74, a)
        } else {
            Color32::from_rgba_unmultiplied(0x2e, 0xc8, 0x4a, a)
        };
        let hdr_col = if p.is_platinum {
            Color32::from_rgba_unmultiplied(0xf5, 0xd4, 0x87, a)
        } else {
            Color32::from_rgba_unmultiplied(0x52, 0xe0, 0x6b, a)
        };
        let (align, offset) = if p.top_pos {
            (Align2::CENTER_TOP, [0.0, 56.0 - (1.0 - alpha) * 14.0])
        } else {
            (Align2::CENTER_BOTTOM, [0.0, -78.0 + (1.0 - alpha) * 14.0])
        };

        egui::Area::new(egui::Id::unique("xbox_preview_toast"))
            .anchor(align, offset)
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.5, rim))
                    .corner_radius(CornerRadius::same(32))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_min_width(360.0);
                        ui.horizontal(|ui| {
                            let (badge_rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
                            let painter = ui.painter();
                            painter.circle_filled(badge_rect.center(), 20.0, ring);
                            theme::star(
                                painter,
                                badge_rect.center(),
                                10.0,
                                Color32::from_rgba_unmultiplied(255, 255, 255, a),
                            );
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&p.header).size(13.0).strong().color(hdr_col));
                                ui.label(
                                    RichText::new(&p.title)
                                        .size(12.5)
                                        .color(Color32::from_rgba_unmultiplied(0xf5, 0xef, 0xfb, a)),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                theme::chip(ui, &p.badge, rim);
                            });
                        });
                    });
            });
    }
}

enum WinButton {
    Minimize,
    Maximize,
    Close,
}

fn window_button(ui: &mut egui::Ui, kind: WinButton) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 26.0), Sense::click());
    let hover = match kind {
        WinButton::Close => theme::ROSE,
        _ => theme::PURPLE_DEEP,
    };
    if response.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(7), theme::alpha(hover, 120));
    }
    let color = if response.hovered() { theme::TEXT } else { theme::MUTED };
    let stroke = Stroke::new(1.4, color);
    let c = rect.center();
    match kind {
        WinButton::Minimize => {
            ui.painter().line_segment([pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)], stroke);
        }
        WinButton::Maximize => {
            ui.painter().rect_stroke(
                egui::Rect::from_center_size(c, vec2(9.0, 9.0)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        WinButton::Close => {
            ui.painter().line_segment([pos2(c.x - 4.5, c.y - 4.5), pos2(c.x + 4.5, c.y + 4.5)], stroke);
            ui.painter().line_segment([pos2(c.x - 4.5, c.y + 4.5), pos2(c.x + 4.5, c.y - 4.5)], stroke);
        }
    }
    response
}

/// The size of everything under a folder, in bytes.
fn folder_size(root: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else { continue };
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The line without the terminal colours the runtime writes (ESC [ ... m).
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            out.push(c);
        }
    }
    out
}
