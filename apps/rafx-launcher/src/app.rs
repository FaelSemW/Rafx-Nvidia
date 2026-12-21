//! The launcher's state and the window around the screens.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke,
    pos2, vec2,
};

use crate::i18n::tr;
use crate::kuromi::Kuromi;
use crate::runner::{RunKind, Runner};
use crate::settings::{self, Language, Settings};
use crate::system::{self, SystemInfo};
use crate::{game, screens, theme};

/// How many log lines the launcher keeps.
const LOG_LINES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Shaders,
    Settings,
}

impl Screen {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Screen::Home => tr(lang, "Início", "Home"),
            Screen::Shaders => "Shaders",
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
}

impl RafxApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::bundle::ensure_runtime();
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_style(&cc.egui_ctx);
        let first_run = !settings::base_dir().join("launcher.json").exists();
        let mut settings = Settings::load();
        let system = system::detect();
        if first_run {
            // A card of 10 GB or less is the Series S profile's, as the docs say.
            settings.console = if system.vram_mb() > 0 && system.vram_mb() <= 10 * 1024 {
                settings::Console::SeriesS
            } else {
                settings::Console::SeriesX
            };
        }
        let game = match &settings.game_exe {
            Some(exe) if exe.is_file() && system::is_game_exe(exe) => GameState::Found(exe.clone()),
            _ => GameState::None,
        };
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
        app.measure_cache();
        app.refresh_discord();
        // A screen can be asked for from outside (a shortcut, or a capture).
        app.screen = match std::env::var("RAFX_LAUNCHER_SCREEN").as_deref() {
            Ok("shaders") => Screen::Shaders,
            Ok("settings") => Screen::Settings,
            _ => Screen::Home,
        };
        app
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
        let amd = false;
        let lang = self.settings.language;
        match Runner::play(&game, &self.settings, amd) {
            Ok(runner) => {
                self.push_log(match lang {
                    Language::Pt => format!(
                        "[rafx] abrindo com o perfil {}. Reabra o jogo após trocar o perfil.",
                        self.settings.input.label(lang)
                    ),
                    Language::En => format!(
                        "[rafx] launching with {} profile. Reopen the game after changing profile.",
                        self.settings.input.label(lang)
                    ),
                });
                self.runner = Some(runner);
                self.refresh_discord();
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
        self.notify(
            match lang {
                Language::Pt => format!("Pedindo permissão de administrador para {heap_mb} MB..."),
                Language::En => format!("Requesting administrator permission for {heap_mb} MB..."),
            },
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
                        self.push_log(match lang {
                            Language::Pt => {
                                format!("[rafx] shader heap da NVIDIA em {current} MB; ajustando para {wanted} MB.")
                            }
                            Language::En => {
                                format!("[rafx] NVIDIA shader heap at {current} MB; setting to {wanted} MB.")
                            }
                        });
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
                            self.notify(
                                match lang {
                                    Language::Pt => format!("Perfil NVIDIA aplicado ({asked} MB)."),
                                    Language::En => format!("NVIDIA profile applied ({asked} MB)."),
                                },
                                false,
                            );
                        }
                        crate::runner::ProfileEvent::Done(code) => self.notify(
                            match lang {
                                Language::Pt => format!(
                                    "O perfil NVIDIA falhou (código {code}). Tente rodar como administrador."
                                ),
                                Language::En => format!(
                                    "NVIDIA profile failed (code {code}). Try running as administrator."
                                ),
                            },
                            true,
                        ),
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
                    self.notify(
                        if error {
                            tr(lang, "Download falhou; veja os logs.", "Download failed; check the logs.")
                        } else {
                            tr(lang, "Download terminou; veja os logs.", "Download finished; check the logs.")
                        },
                        error,
                    );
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
                        self.notify(
                            match lang {
                                Language::Pt => format!("A pré-compilação terminou com código {code}."),
                                Language::En => format!("Precompilation finished with code {code}."),
                            },
                            true,
                        );
                    }
                    (RunKind::Play, code) => {
                        self.push_log(match lang {
                            Language::Pt => format!("[rafx] o jogo foi encerrado (código {code})."),
                            Language::En => format!("[rafx] game exited (code {code})."),
                        });
                    }
                }
            }
        }
        if self.runner.is_some() || self.search.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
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

            let buttons = 3.0 * 30.0;
            let drag_width = (ui.available_width() - buttons - 8.0).max(0.0);
            let (drag_rect, drag) = ui.allocate_exact_size(vec2(drag_width, 28.0), Sense::click_and_drag());
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if drag.double_clicked() {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            let _ = drag_rect;

            if window_button(ui, WinButton::Minimize).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            if window_button(ui, WinButton::Maximize).clicked() {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            if window_button(ui, WinButton::Close).clicked() {
                if self.runner.is_some() {
                    self.cancel_run();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::hover());
            theme::paint_image(ui, rect, self.kuromi.texture(false));
            ui.vertical(|ui| {
                ui.label(RichText::new("Rafx").font(theme::display(26.0)).color(theme::TEXT));
                ui.label(RichText::new("0.1").size(10.0).color(theme::MUTED));
            });
        });
        ui.add_space(30.0);
        for screen in [Screen::Home, Screen::Shaders, Screen::Settings] {
            if self.nav_item(ui, screen).clicked() {
                self.screen = screen;
            }
            ui.add_space(4.0);
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(16.0);
            ui.label(RichText::new("Rafx 0.1.0").size(10.5).color(theme::FAINT));
            ui.add_space(6.0);
            let width_each = ((ui.available_width() - 8.0) / 2.0).max(40.0);
            if crate::i18n::language_switcher(ui, &mut self.settings, ["PT", "EN"], width_each) {
                self.refresh_discord();
            }
        });
    }

    fn nav_item(&self, ui: &mut egui::Ui, screen: Screen) -> egui::Response {
        let selected = self.screen == screen;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, CornerRadius::same(11), theme::alpha(theme::PINK, 24));
            painter.rect_stroke(
                rect,
                CornerRadius::same(11),
                Stroke::new(1.0, theme::alpha(theme::PINK, 70)),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(11), theme::alpha(theme::PURPLE_DEEP, 60));
        }
        let color = if selected { theme::PINK } else { theme::MUTED };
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
        self.poll_background(&ctx);

        egui::Panel::top("titlebar")
            .exact_size(44.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin { left: 14, right: 10, top: 8, bottom: 4 }),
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
                Screen::Shaders => screens::shaders::show(self, ui),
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
