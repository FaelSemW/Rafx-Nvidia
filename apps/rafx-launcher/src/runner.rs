//! Running the Rafx runtime: the title itself, the shader precompiler, and
//! the elevated NVIDIA profile step.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use crate::i18n::{tf, tr};
use crate::settings::{Language, Settings, game_dir};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Play,
    Precompile,
}

impl RunKind {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            RunKind::Play => tr(lang, "Jogo aberto", "Game running"),
            RunKind::Precompile => tr(lang, "Pré-compilando shaders", "Precompiling shaders"),
        }
    }
}

/// What the runtime last said about pipeline compilation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub made: u64,
    pub loaded: u64,
    pub pending: u64,
    pub done: bool,
}

impl Progress {
    /// 0 to 1; while the runtime still queues pipelines the made share of
    /// everything it touched is shown (never a full bar before `done`).
    pub fn fraction(&self) -> f32 {
        if self.done {
            return 1.0;
        }
        let total = self.made + self.pending;
        if total == 0 {
            return 0.0;
        }
        ((self.made as f64 / total as f64) as f32).min(0.99)
    }

    /// Reads one line of the runtime's machine-readable progress report,
    /// wherever in the line it sits (the log puts its own prefix before it).
    fn parse(line: &str) -> Option<Progress> {
        const MARKER: &str = "RAFXPIPELINE ";
        let at = line.find(MARKER)?;
        let rest = line[at + MARKER.len()..].trim();
        if rest.starts_with("done") {
            return Some(Progress { done: true, ..Progress::default() });
        }
        let mut progress = Progress::default();
        for field in rest.split_whitespace() {
            let Some((key, value)) = field.split_once('=') else { continue };
            let Ok(value) = value.parse::<u64>() else { continue };
            match key {
                "made" => progress.made = value,
                "loaded" => progress.loaded = value,
                "pending" => progress.pending = value,
                _ => {}
            }
        }
        Some(progress)
    }
}

pub struct Runner {
    pub kind: RunKind,
    child: Child,
    lines: Receiver<String>,
    pub progress: Progress,
    pub exit: Option<ExitStatus>,
    pub started: Instant,
    pub last_output: Instant,
    /// The run's log in `RafxNvidiaBenchmark\logs`, when it could be opened.
    log_file: Option<std::fs::File>,
}

impl Runner {
    fn spawn(kind: RunKind, mut command: Command) -> std::io::Result<Runner> {
        if let Some(dir) = crate::deps::dlss_model_dir() {
            command.env("RAFX_DLSS_PATH", dir);
        }
        if let Some(dir) = crate::deps::streamline_dir() {
            command.env("RAFX_STREAMLINE_DIR", dir);
        }
        command.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let log_file = open_log();
        let (tx, lines) = channel();
        if let Some(out) = child.stdout.take() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            });
        }
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            });
        }
        Ok(Runner {
            kind,
            child,
            lines,
            progress: Progress::default(),
            exit: None,
            started: Instant::now(),
            last_output: Instant::now(),
            log_file,
        })
    }

    /// Builds the `rafx.exe run` command and environment variables from launcher settings.
    pub(crate) fn build_play_command(game: &Path, settings: &Settings) -> Command {
        let mut command = Command::new(rafx_exe());
        let data_dir = crate::settings::base_dir().join("data");
        let cache_dir = crate::settings::base_dir().join("cache");
        let bindings = crate::settings::bindings_ini_path();
        command
            .arg("run")
            .arg(game)
            .arg("--execute")
            .arg("--console")
            .arg(settings.console.flag())
            .env("RAFX_GAME_DIR", game_dir(game))
            .env("RAFX_DATA_DIR", &data_dir)
            .env("RAFX_CACHE_DIR", &cache_dir)
            .env("RAFX_MNK_BINDINGS", &bindings)
            .env("RAFX_MNK", settings.input.controls())
            .env(
                "RAFX_DUALSENSE",
                if settings.input.dualsense_on(settings.dualsense_mode) { "1" } else { "0" },
            )
            .env(
                "RAFX_DS_SDL",
                if settings.dualsense_mode == crate::settings::DualSenseMode::Sdl { "1" } else { "0" },
            )
            .env("RAFX_DS_TRIGGERS", if settings.ds_triggers { "1" } else { "0" })
            .env("RAFX_DS_TRIGGER_STRENGTH", settings.ds_trigger_strength.env_value())
            .env("RAFX_DS_HAPTICS", if settings.ds_haptics { "1" } else { "0" })
            .env("RAFX_HAPTICS_GAIN_DB", settings.haptics_gain_db.to_string())
            .env("RAFX_DS_LIGHTBAR", settings.ds_lightbar.env_value())
            .env("RAFX_DS_TOUCHPAD", settings.ds_touchpad.env_value())
            .env("RAFX_HIDE_PIPELINE_BANNER", "1")
            .env(
                "RAFX_OVERLAY_THEME",
                format!(
                    "bg=0d0815;bg-elevated=1a1127;surface=211732;surface-hover=2a1d40;border=2e2144;border-strong=3a2953;fg=f5effb;fg-muted=a593bc;fg-subtle=6f6087;accent={};ok=93e6c2;warn=f3c874;danger=f4829c",
                    match settings.accent_tint {
                        crate::settings::AccentTint::Pink => "f4a3c8",
                        crate::settings::AccentTint::Lavender => "c3abec",
                        crate::settings::AccentTint::Mint => "93e6c2",
                        crate::settings::AccentTint::Gold => "f3c874",
                    }
                ),
            )
            .env("RAFX_OVERLAY_OPACITY", settings.perf_opacity.clamp(40, 100).to_string())
            .env("RAFX_PANEL_SCALE", format!("{}%", settings.perf_scale.clamp(50, 175)))
            .env("RAFX_MENU_SCALE", format!("{}%", settings.menu_scale.clamp(75, 115)))
            .env("RAFX_WEATHER_FIX", if settings.weather_fix { "1" } else { "0" });
        if settings.gpu_dred {
            command.env("RAFX_D3D12_DRED", "1");
        }
        command
            .env("RAFX_PERF_OVERLAY", if settings.perf_visible { "mini" } else { "off" })
            .env("RAFX_PERF_LAYOUT", format!("{},{}", settings.perf_corner.value(), settings.perf_scale.clamp(50, 175)))
            .env("RAFX_ACHIEVEMENTS", if settings.achievement_popups { "1" } else { "0" })
            .env("RAFX_ACHIEVEMENT_SOUND", if settings.achievement_sound { "1" } else { "0" })
            .env("RAFX_ACHIEVEMENT_POS", settings.achievement_pos.env_value())
            .env(
                "RAFX_ACHIEVEMENT_LABEL",
                crate::i18n::tr(settings.language, "Conquista desbloqueada", "Achievement unlocked"),
            )
            .env(
                "RAFX_ACHIEVEMENT_SINGULAR",
                crate::i18n::tr(settings.language, "Conquista", "Achievement"),
            );
        if !settings.ds_trigger_rumble {
            command.env("RAFX_DS_TRIGGER_RUMBLE", "wall");
        }
        // `Prompts`, `frame_rate`, `upscaler`, and `upscaler_mode` are synchronized via
        // `bindings.ini` / `settings.ini` instead of locking env vars so F10 stays live and editable.
        if let Some(locale) = settings.game_language.locale_tag() {
            command.env("RAFX_GAME_LANGUAGE", locale);
        }
        if settings.lazy_pipelines {
            command.env("RAFX_LAZY_PIPELINES", "1");
        }
        command.env("RAFX_RT", settings.ray_tracing.env_value());
        if let Some(val) = settings.rt_fast_trace.env_value() {
            command.env("RAFX_RT_FAST_TRACE", val);
        }
        if let Some(val) = settings.async_compute.value() {
            command.env("RAFX_ASYNC_COMPUTE", val);
        }
        if settings.kept_mips_mb > 0 {
            command.env("RAFX_KEPT_MIPS_MB", settings.kept_mips_mb.to_string());
        }
        if settings.dstorage_cache_gb > 0 {
            command.env("RAFX_DSTORAGE_CACHE_GB", settings.dstorage_cache_gb.to_string());
        }
        if let Some(preset) = settings.dlss_preset.value() {
            command.env("RAFX_DLSS_PRESET", preset);
        }
        if let Some(mode) = settings.dlss_int8.env_value() {
            command
                .env("RAFX_DLSS_INT8", mode)
                .env("RAFX_DLSS_INT8_FG", if settings.dlss_int8_fg { "1" } else { "0" });
            if let Some(dir) = crate::deps::dlss_int8_dir(settings.dlss_int8_dir.as_deref()) {
                command.env("RAFX_DLSS_INT8_DIR", dir);
            }
        }
        if settings.mfg_unlocker
            && let Some(dll) = crate::deps::mfg_unlocker_path(settings.mfg_unlocker_dll.as_deref())
        {
            command.env("RAFX_MFG_UNLOCKER", dll);
        }
        if settings.ultrawide {
            command.env("RAFX_ULTRAWIDE", "1");
        }
        if let Some(vsync) = settings.vsync.value() {
            command.env("RAFX_VSYNC", vsync);
        }
        if !settings.allow_tearing {
            command.env("RAFX_NO_TEARING", "1");
        }
        if settings.hdr_max_nits > 0 {
            command.env("RAFX_HDR_MAX_NITS", settings.hdr_max_nits.to_string());
        }
        if let Some(bias_x10) = settings.mip_bias_x10 {
            command.env("RAFX_MIP_BIAS", format!("{:.1}", f32::from(bias_x10) / 10.0));
        }
        let start = &settings.start;
        if let Some(res) = start.resolution.value() {
            command.env("RAFX_RESOLUTION", res);
        }
        if start.stream_budget > 0 {
            command.arg("--stream-budget").arg(start.stream_budget.to_string());
        }
        if let Some(value) = settings.compile_threads.value() {
            command.env("RAFX_PRELOAD_THREADS", value);
        }
        if let Some(value) = settings.record_threads.value() {
            command.env("RAFX_SUBRENDER_WORKERS", value);
        }
        if crate::deps::fsr_present() {
            command.env("RAFX_FSR_PATH", crate::deps::fsr_dir());
        }
        if let Some(dir) = crate::deps::xess_dir(settings.xess_dir.as_deref()) {
            command.env("RAFX_XESS_PATH", dir);
        }
        if let Some(owned) = owned_env_value(settings) {
            command.env("RAFX_OWNED", owned);
        }
        command
    }

    /// Opens the title with the chosen console and input.
    pub fn play(game: &Path, settings: &Settings) -> std::io::Result<Runner> {
        Self::spawn(RunKind::Play, Self::build_play_command(game, settings))
    }

    /// Compiles the title's pipelines with the window hidden, so the cache is
    /// warm before the first real launch.
    pub fn precompile(game: &Path, settings: &Settings) -> std::io::Result<Runner> {
        let mut command = Command::new(rafx_exe());
        command
            .arg("precompile")
            .arg(game)
            .arg("--console")
            .arg(settings.console.flag())
            .env("RAFX_GAME_DIR", game_dir(game))
            .env("RAFX_DATA_DIR", crate::settings::base_dir().join("data"))
            .env("RAFX_CACHE_DIR", crate::settings::base_dir().join("cache"))
            .env("RAFX_HIDE_PIPELINE_BANNER", "1")
            .env("RAFX_WINDOW_HIDDEN", "1");
        if let Some(value) = settings.compile_threads.value() {
            command.env("RAFX_PRELOAD_THREADS", value);
        }
        Self::spawn(RunKind::Precompile, command)
    }

    /// Reads everything the runtime said since the last poll: the new log
    /// lines and, once it ended, its exit code.
    pub fn poll(&mut self) -> (Vec<String>, Option<i32>) {
        let mut lines = Vec::new();
        while let Ok(line) = self.lines.try_recv() {
            self.last_output = Instant::now();
            if let Some(progress) = Progress::parse(&line) {
                self.progress = progress;
            } else {
                if let Some(file) = &mut self.log_file {
                    use std::io::Write as _;
                    let _ = writeln!(file, "{line}");
                }
                lines.push(line);
            }
        }
        if self.exit.is_none() {
            if let Ok(Some(status)) = self.child.try_wait() {
                self.exit = Some(status);
            }
        }
        (lines, self.exit.as_ref().map(|status| status.code().unwrap_or(-1)))
    }

    pub fn elapsed(&self) -> std::time::Duration {
        self.started.elapsed()
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

/// The Rafx runtime beside the launcher: the one this launcher carries and
/// unpacked, then next to it, then in `bin\` above it, then whatever the PATH
/// knows.
pub fn rafx_exe() -> PathBuf {
    if let Some(exe) = crate::bundle::runtime() {
        return exe;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join("rafx.exe");
            if beside.is_file() {
                return beside;
            }
            let bin = dir.parent().map(|p| p.join("bin").join("rafx.exe"));
            if let Some(bin) = bin {
                if bin.is_file() {
                    return bin;
                }
            }
        }
    }
    PathBuf::from("rafx.exe")
}

/// The shader heap this card should have, in MiB: the package docs give 1024
/// for cards of 10 GB or less and 2048 for larger ones.
pub fn recommended_heap_mb(vram_mb: u64) -> u32 {
    if vram_mb > 0 && vram_mb <= 10 * 1024 { 1024 } else { 2048 }
}

/// Reads the heap (MiB) out of what `rafx nv-profile` prints: a row with
/// `shader heap 1024 MiB (0x...)`, or `shader heap not set (the driver's
/// 512 MiB)`, which is the driver's 512. `None` when there is no such row
/// (no NVIDIA driver, lookup failed): unknown, not 512.
pub fn parse_heap_status(text: &str) -> Option<u32> {
    const KEY: &str = "shader heap ";
    for line in text.lines() {
        let Some(at) = line.find(KEY) else { continue };
        let rest = line[at + KEY.len()..].trim_start();
        if rest.starts_with("not set") {
            return Some(512);
        }
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(mb) = digits.parse::<u32>() {
            if mb > 0 && rest[digits.len()..].trim_start().starts_with("MiB") {
                return Some(mb);
            }
        }
    }
    None
}

/// The shader heap the driver gives `rafx.exe` now (no administrator
/// needed). Blocks while the runtime runs: call it off the UI thread.
pub fn nv_heap_status() -> Option<u32> {
    let mut command = Command::new(rafx_exe());
    command.arg("nv-profile").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                let out = child.wait_with_output().ok()?;
                return parse_heap_status(&String::from_utf8_lossy(&out.stdout));
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod heap_tests {
    use super::{parse_heap_status, recommended_heap_mb};

    #[test]
    fn heap_row_is_read_in_mib() {
        let set = "rafx.exe: profile \"Rafx (shader heap)\", matched application \"rafx.exe\" (lookup \"x\"), shader heap 1024 MiB (0x40000000)";
        assert_eq!(parse_heap_status(set), Some(1024));
        let unset = "rafx.exe: in no profile, shader heap not set (the driver's 512 MiB); lookup \"x\"";
        assert_eq!(parse_heap_status(unset), Some(512));
        assert_eq!(parse_heap_status("nothing here"), None);
        assert_eq!(parse_heap_status(""), None);
    }

    #[test]
    fn recommended_heap_follows_vram() {
        assert_eq!(recommended_heap_mb(0), 2048);
        assert_eq!(recommended_heap_mb(8 * 1024), 1024);
        assert_eq!(recommended_heap_mb(10 * 1024), 1024);
        assert_eq!(recommended_heap_mb(12 * 1024), 2048);
    }
}

/// How an NVIDIA profile request ended.
#[derive(Debug)]
pub enum ProfileEvent {
    /// The elevated runtime ran and left with this code (0: applied).
    Done(u32),
    /// The user said no to the administrator prompt.
    Cancelled,
    Failed(String),
}

/// Asks for the NVIDIA shader heap in an elevated runtime. The request is
/// waited on in a thread of its own: the UAC prompt must not hold the UI.
pub fn nv_profile(heap_mb: u32, lang: Language, tx: std::sync::mpsc::Sender<ProfileEvent>) {
    std::thread::spawn(move || {
        let _ = tx.send(elevate_nv_profile(heap_mb, lang));
    });
}

#[cfg(windows)]
fn elevate_nv_profile(heap_mb: u32, lang: Language) -> ProfileEvent {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::core::PCWSTR;

    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let verb = wide("runas");
    let file = wide(&rafx_exe().to_string_lossy());
    let params = wide(&format!("nv-profile --mb {heap_mb}"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        // SW_HIDE: the elevated step gets no console window.
        nShow: 0,
        ..Default::default()
    };
    // SAFETY: `info` is fully initialized and the strings live until it returns.
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        let code = e.code().0 as u32;
        // ERROR_CANCELLED: the user said no to the UAC prompt.
        if code == 0x8007_04C7 {
            return ProfileEvent::Cancelled;
        }
        let code_hex = format!("{code:08X}");
        return ProfileEvent::Failed(tf(
            lang,
            "administrator prompt failed to start (0x{0})",
            &[&code_hex],
        ));
    }
    if info.hProcess.is_invalid() {
        return ProfileEvent::Failed(
            tr(lang, "sem processo para acompanhar", "no process handle returned").to_owned(),
        );
    }
    // SAFETY: a process handle this call owns until it is closed here.
    unsafe {
        let wait = WaitForSingleObject(info.hProcess, 60_000);
        let mut code = 0u32;
        let completed = wait == WAIT_OBJECT_0 && GetExitCodeProcess(info.hProcess, &mut code).is_ok();
        let _ = CloseHandle(info.hProcess);
        if completed {
            ProfileEvent::Done(code)
        } else if wait == WAIT_TIMEOUT {
            ProfileEvent::Failed(
                tr(
                    lang,
                    "O driver demorou para responder. Reabra o launcher para consultar o valor.",
                    "Driver timed out. Reopen the launcher to check the value.",
                )
                .to_owned(),
            )
        } else {
            ProfileEvent::Failed(
                tr(
                    lang,
                    "Não foi possível confirmar a alteração no driver NVIDIA.",
                    "Could not confirm the NVIDIA driver change.",
                )
                .to_owned(),
            )
        }
    }
}

#[cfg(not(windows))]
fn elevate_nv_profile(_heap_mb: u32, lang: Language) -> ProfileEvent {
    ProfileEvent::Failed(
        tr(
            lang,
            "O perfil NVIDIA só existe no Windows.",
            "NVIDIA driver profile is Windows-only.",
        )
        .to_owned(),
    )
}

/// Opens `RafxNvidiaBenchmark\logs\play-nvidia-fire-v5.log` for this run, with a dated header.
fn open_log() -> Option<std::fs::File> {
    use std::io::Write as _;
    let path = crate::settings::base_dir().join("logs").join("play-nvidia-fire-v5.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok()?;
    let _ = writeln!(file, "==== Rafx, {} ====", stamp());
    Some(file)
}

/// The time now, as `YYYY-MM-DD HH:MM:SS UTC`.
fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    stamp_at(secs)
}

/// [`stamp`] of Unix `secs`.
fn stamp_at(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Howard Hinnant's civil_from_days.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Microsoft Store durable ID for the Ultimate Edition Upgrade (`xstore::owned_ids`).
const ULTIMATE_EDITION_ID: &str = "9PN4LLBR8RCH";
/// Microsoft Store durable ID for the Vice City Pack (`xstore::owned_ids`).
const VICE_CITY_PACK_ID: &str = "9PLVSSH8849X";

/// Builds the comma-separated `RAFX_OWNED` env value for enabled store add-ons.
fn owned_env_value(settings: &Settings) -> Option<String> {
    let owned: Vec<&str> = [
        (settings.ultimate_edition, ULTIMATE_EDITION_ID),
        (settings.vice_city_pack, VICE_CITY_PACK_ID),
    ]
    .into_iter()
    .filter_map(|(enabled, id)| enabled.then_some(id))
    .collect();
    (!owned.is_empty()).then(|| owned.join(","))
}

#[cfg(test)]
mod tests {
    use super::{Settings, ULTIMATE_EDITION_ID, VICE_CITY_PACK_ID, owned_env_value, stamp_at};

    #[test]
    fn owned_add_ons_set_rafx_owned_store_ids() {
        let mut settings = Settings::default();
        assert_eq!(owned_env_value(&settings), None);
        settings.ultimate_edition = true;
        assert_eq!(owned_env_value(&settings).as_deref(), Some(ULTIMATE_EDITION_ID));
        settings.vice_city_pack = true;
        assert_eq!(owned_env_value(&settings).as_deref(), Some("9PN4LLBR8RCH,9PLVSSH8849X"));
        settings.ultimate_edition = false;
        assert_eq!(owned_env_value(&settings).as_deref(), Some(VICE_CITY_PACK_ID));
    }

    #[test]
    fn play_command_maps_env_vars_cleanly() {
        use std::ffi::OsStr;
        use std::path::PathBuf;
        use crate::settings::{
            DlssInt8Mode, InputKind, RayTracingMode, Resolution, RtFastTraceMode, Upscaler,
            UpscalerScale,
        };

        let mut settings = Settings::default();
        let dir = std::env::temp_dir().join(format!("rafx-runner-env-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mfg_dll = dir.join("mfg.dll");
        std::fs::write(&mfg_dll, b"mz").unwrap();
        let game = dir.join("game_scarlett_master.exe");

        // Default: tearing on (no RAFX_NO_TEARING), Auto input leaves RAFX_PROMPTS unset.
        let envs_default: std::collections::HashMap<String, String> = super::Runner::build_play_command(&game, &settings)
            .get_envs()
            .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v.and_then(OsStr::to_str)?.to_owned())))
            .collect();
        assert!(!envs_default.contains_key("RAFX_NO_TEARING"));
        assert!(!envs_default.contains_key("RAFX_TEARING"));
        assert!(!envs_default.contains_key("RAFX_PROMPTS"));
        assert!(!envs_default.contains_key("RAFX_VIEW_HEAP"));
        assert!(!envs_default.contains_key("RAFX_WAIT_PIPELINES"));
        assert!(!envs_default.contains_key("RAFX_D3D12_DRED"));
        assert_eq!(envs_default.get("RAFX_RT").map(String::as_str), Some("hardware"));
        assert!(!envs_default.contains_key("RAFX_RT_FAST_TRACE"));

        // Toggled options: tearing disabled, MFG unlocker DLL path, valid DLSS INT8 preset, XeSS + 16:10 res.
        settings.allow_tearing = false;
        settings.input = InputKind::PlayStation;
        settings.dlss_int8 = DlssInt8Mode::AutoPrecision;
        settings.dlss_int8_fg = false;
        settings.mfg_unlocker = true;
        settings.mfg_unlocker_dll = Some(mfg_dll.clone());
        settings.start.upscaler = Upscaler::Xess;
        settings.start.scale = UpscalerScale::UltraQuality;
        settings.start.resolution = Resolution::P1600;
        settings.ray_tracing = RayTracingMode::Off;
        settings.rt_fast_trace = RtFastTraceMode::All;

        let envs_custom: std::collections::HashMap<String, String> = super::Runner::build_play_command(&game, &settings)
            .get_envs()
            .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v.and_then(OsStr::to_str)?.to_owned())))
            .collect();
        assert_eq!(envs_custom.get("RAFX_NO_TEARING").map(String::as_str), Some("1"));
        assert!(!envs_custom.contains_key("RAFX_PROMPTS"));
        assert!(!envs_custom.contains_key("RAFX_FRAME_RATE"));
        assert!(!envs_custom.contains_key("RAFX_UPSCALER"));
        assert!(!envs_custom.contains_key("RAFX_UPSCALER_SCALE"));
        assert_eq!(envs_custom.get("RAFX_DLSS_INT8").map(String::as_str), Some("auto-precision"));
        assert_eq!(envs_custom.get("RAFX_DLSS_INT8_FG").map(String::as_str), Some("0"));
        assert_eq!(envs_custom.get("RAFX_MFG_UNLOCKER").map(PathBuf::from).as_ref(), Some(&mfg_dll));
        assert_eq!(envs_custom.get("RAFX_RESOLUTION").map(String::as_str), Some("2560x1600"));
        assert_eq!(envs_custom.get("RAFX_RT").map(String::as_str), Some("off"));
        assert_eq!(envs_custom.get("RAFX_RT_FAST_TRACE").map(String::as_str), Some("all"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_stamp_is_the_date_of_the_seconds() {
        assert_eq!(stamp_at(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(stamp_at(86_400 + 3_661), "1970-01-02 01:01:01 UTC");
        assert_eq!(stamp_at(1_000_000_000), "2001-09-09 01:46:40 UTC");
    }
}
