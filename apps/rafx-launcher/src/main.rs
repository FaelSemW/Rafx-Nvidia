//! Rafx: the launcher.

// No console window in the release build: the launcher is a window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod achievements;
mod app;
mod assets;
mod bundle;
mod deps;
mod discord;
mod game;
mod i18n;
mod ingame;
mod kuromi;
mod runner;
mod saves;
mod screens;
mod settings;
mod system;
mod theme;
mod updater;

fn main() -> eframe::Result<()> {
    updater::cleanup_old_launcher();
    let cfg = settings::Settings::load();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([1160.0, 720.0])
        .with_min_inner_size([980.0, 640.0])
        .with_decorations(false)
        .with_icon(kuromi::icon());
    if cfg.remember_window {
        if let Some([w, h]) = cfg.window_size {
            if w >= 980.0 && h >= 640.0 && w <= 7680.0 && h <= 4320.0 {
                viewport = viewport.with_inner_size([w, h]);
            }
        }
        if cfg.window_maximized {
            viewport = viewport.with_maximized(true);
        }
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Rafx",
        options,
        Box::new(|cc| Ok(Box::new(app::RafxApp::new(cc)))),
    )
}
