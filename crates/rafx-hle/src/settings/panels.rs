//! Live runtime overlay controls inside F10 (`panel_position`, `menu_scale`,
//! `overlay_opacity`) seeded from environment variables without locking out live tuning.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use rafx_gpu::overlay::{self, Corner};

pub(super) const MENU_SCALES: [u32; 9] = [75, 80, 85, 90, 95, 100, 105, 110, 115];
pub(super) const OPACITY_STEPS: [u32; 13] = [40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100];

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static ENV_PANEL_SCALE: AtomicU32 = AtomicU32::new(100);
static ENV_CORNER: AtomicU32 = AtomicU32::new(0);
static ENV_MENU_SCALE: AtomicU32 = AtomicU32::new(100);
static ENV_OPACITY: AtomicU32 = AtomicU32::new(88);
static OVERLAY_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn overlay_path_lock() -> &'static Mutex<Option<PathBuf>> {
    OVERLAY_PATH.get_or_init(|| Mutex::new(None))
}

fn corner_tag(c: Corner) -> &'static str {
    match c {
        Corner::TopLeft => "top-left",
        Corner::TopRight => "top-right",
        Corner::BottomLeft => "bottom-left",
        Corner::BottomRight => "bottom-right",
    }
}

fn save_overlay_ini() {
    let Some(path) = overlay_path_lock().lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    let pos = corner_tag(overlay::panel_position());
    let menu = overlay::menu_scale();
    let op = overlay::opacity();
    let body = format!(
        "# Overlay preferences synchronized with Rafx Launcher & F10.\n\
         panel_position = {pos}\n\
         menu_scale = {menu}%\n\
         overlay_opacity = {op}%\n"
    );
    let tmp = path.with_extension("ini.new");
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

pub(super) fn init_for(settings_path: &Path) {
    let path = settings_path.with_file_name("overlay.ini");
    *overlay_path_lock().lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
    init_from_env();
}

pub(super) fn init_from_env() {
    if INITIALIZED.swap(true, Ordering::AcqRel) {
        return;
    }
    let layout = std::env::var("RAFX_PERF_LAYOUT").unwrap_or_default();
    let (corner_s, scale_s) = layout.split_once(',').unwrap_or((&layout, ""));
    let env_corner = Corner::parse(corner_s);
    ENV_CORNER.store(env_corner as u32, Ordering::Relaxed);

    let pscale = std::env::var("RAFX_PANEL_SCALE")
        .ok()
        .and_then(|s| s.trim().trim_end_matches('%').parse::<u32>().ok())
        .or_else(|| scale_s.trim().trim_end_matches('%').parse::<u32>().ok())
        .unwrap_or(100)
        .clamp(50, 175);
    ENV_PANEL_SCALE.store(pscale, Ordering::Relaxed);
    overlay::set_panel_scale(pscale);

    let env_mscale = std::env::var("RAFX_MENU_SCALE")
        .ok()
        .and_then(|s| s.trim().trim_end_matches('%').parse::<u32>().ok())
        .unwrap_or(100)
        .clamp(75, 115);
    ENV_MENU_SCALE.store(env_mscale, Ordering::Relaxed);

    let env_op = std::env::var("RAFX_OVERLAY_OPACITY")
        .ok()
        .and_then(|s| s.trim().trim_end_matches('%').parse::<u32>().ok())
        .unwrap_or(88)
        .clamp(40, 100);
    ENV_OPACITY.store(env_op, Ordering::Relaxed);

    let mut corner = env_corner;
    let mut mscale = env_mscale;
    let mut op = env_op;
    if let Some(path) = overlay_path_lock().lock().unwrap_or_else(|e| e.into_inner()).clone()
        && let Ok(text) = std::fs::read_to_string(&path)
    {
        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with(['#', ';']) {
                continue;
            }
            let Some((k, v)) = t.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "panel_position" => corner = Corner::parse(v),
                "menu_scale" => {
                    if let Ok(n) = v.trim_end_matches('%').trim().parse::<u32>() {
                        mscale = n.clamp(75, 115);
                    }
                }
                "overlay_opacity" => {
                    if let Ok(n) = v.trim_end_matches('%').trim().parse::<u32>() {
                        op = n.clamp(40, 100);
                    }
                }
                _ => {}
            }
        }
    }
    overlay::set_panel_position(corner);
    overlay::set_menu_scale(mscale);
    overlay::set_opacity(op);
}

pub(super) fn default_panel_scale() -> u32 {
    init_from_env();
    ENV_PANEL_SCALE.load(Ordering::Relaxed)
}

pub(super) fn position_index() -> usize {
    init_from_env();
    overlay::panel_position().index()
}

pub(super) fn set_position_index(idx: usize) {
    init_from_env();
    overlay::set_panel_position(Corner::from_index(idx));
    save_overlay_ini();
}

pub(super) fn default_position_index() -> usize {
    init_from_env();
    ENV_CORNER.load(Ordering::Relaxed) as usize
}

pub(super) fn menu_scale_index() -> usize {
    init_from_env();
    let cur = overlay::menu_scale();
    MENU_SCALES
        .iter()
        .enumerate()
        .min_by_key(|&(_, &v)| v.abs_diff(cur))
        .map_or(5, |(i, _)| i)
}

pub(super) fn set_menu_scale_index(idx: usize) {
    init_from_env();
    if let Some(&v) = MENU_SCALES.get(idx) {
        overlay::set_menu_scale(v);
        save_overlay_ini();
    }
}

pub(super) fn default_menu_scale_index() -> usize {
    init_from_env();
    let def = ENV_MENU_SCALE.load(Ordering::Relaxed);
    MENU_SCALES
        .iter()
        .enumerate()
        .min_by_key(|&(_, &v)| v.abs_diff(def))
        .map_or(5, |(i, _)| i)
}

pub(super) fn opacity_index() -> usize {
    init_from_env();
    let cur = overlay::opacity();
    OPACITY_STEPS
        .iter()
        .enumerate()
        .min_by_key(|&(_, &v)| v.abs_diff(cur))
        .map_or(9, |(i, _)| i)
}

pub(super) fn set_opacity_index(idx: usize) {
    init_from_env();
    if let Some(&v) = OPACITY_STEPS.get(idx) {
        overlay::set_opacity(v);
        save_overlay_ini();
    }
}

pub(super) fn default_opacity_index() -> usize {
    init_from_env();
    let def = ENV_OPACITY.load(Ordering::Relaxed);
    OPACITY_STEPS
        .iter()
        .enumerate()
        .min_by_key(|&(_, &v)| v.abs_diff(def))
        .map_or(9, |(i, _)| i)
}
