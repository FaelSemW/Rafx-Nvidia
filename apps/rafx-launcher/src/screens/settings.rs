//! Reorganized settings tabs (Graphics, Display, Controls, Game, Launcher, Advanced),
//! preserving the Kuromi dark-purple card design while giving full parity.

use eframe::egui::{self, RichText};

use crate::app::{RafxApp, Screen, human_size};
use crate::i18n::{Language, tr};
use crate::settings::{
    AccentTint, AchievementPosition, AsyncComputeMode, CompileThreads, DlssInt8Mode, DlssPreset,
    DualSenseMode, GameLanguage, LightbarMode, PerfCorner, RayTracingMode, RecordThreads,
    RtFastTraceMode, TouchpadMode, TriggerStrength, VSyncMode,
};
use crate::{theme, updater};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    Graphics,
    Display,
    Controls,
    Game,
    Launcher,
    Advanced,
}

impl SettingsTab {
    pub const ALL: [Self; 6] = [
        Self::Graphics,
        Self::Display,
        Self::Controls,
        Self::Game,
        Self::Launcher,
        Self::Advanced,
    ];

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Graphics => tr(lang, "Gráficos", "Graphics"),
            Self::Display => tr(lang, "Tela & HUD", "Display"),
            Self::Controls => tr(lang, "Controles", "Controls"),
            Self::Game => tr(lang, "Jogo & Dados", "Game"),
            Self::Launcher => "Launcher",
            Self::Advanced => tr(lang, "Avançado", "Advanced"),
        }
    }
}

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr(lang, "Ajustes", "Settings"))
                .font(theme::display(32.0))
                .color(theme::TEXT),
        );
        theme::chip(
            ui,
            concat!("v", env!("CARGO_PKG_VERSION")),
            theme::LAVENDER,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::pill(
                ui,
                tr(lang, "Opções In Game (F10)", "In Game Settings (F10)"),
                false,
            )
            .clicked()
            {
                app.screen = Screen::InGame;
            }
        });
    });
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        for tab in SettingsTab::ALL {
            let label = tab.label(lang);
            let w = (label.chars().count() as f32 * 8.4 + 28.0).max(96.0);
            if theme::segment(ui, label, app.settings_tab == tab, w).clicked() {
                app.settings_tab = tab;
            }
        }
    });
    ui.add_space(10.0);

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match app.settings_tab {
        SettingsTab::Graphics => show_graphics(app, ui),
        SettingsTab::Display => show_display(app, ui),
        SettingsTab::Controls => show_controls(app, ui),
        SettingsTab::Game => show_game(app, ui),
        SettingsTab::Launcher => show_launcher(app, ui),
        SettingsTab::Advanced => show_advanced(app, ui),
    });
}

fn show_graphics(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut changed = false;

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(190.0);
            theme::card_title(ui, "DLSS & Frame Generation");

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Preset DLSS", "DLSS Preset")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_dlss_preset")
                        .selected_text(app.settings.dlss_preset.label(lang))
                        .show_ui(ui, |ui| {
                            for p in DlssPreset::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.dlss_preset, p, p.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "DLSS INT8 / FP16 (GTX / legado)", "DLSS INT8 / FP16 fallback"))
                        .size(12.5)
                        .color(theme::MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_dlss_int8")
                        .selected_text(app.settings.dlss_int8.label(lang))
                        .show_ui(ui, |ui| {
                            for mode in DlssInt8Mode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.dlss_int8, mode, mode.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            if app.settings.dlss_int8 != DlssInt8Mode::Off {
                changed |= theme::toggle(
                    ui,
                    tr(lang, "DLSS INT8 Frame Generation", "DLSS INT8 Frame Generation"),
                    &mut app.settings.dlss_int8_fg,
                )
                .changed();
                let int8_ok = crate::deps::dlss_int8_dir(app.settings.dlss_int8_dir.as_deref()).is_some();
                ui.horizontal(|ui| {
                    theme::status_dot(
                        ui,
                        if int8_ok { theme::MINT } else { theme::GOLD },
                        if int8_ok {
                            tr(lang, "dlssg_sm86.dll encontrado", "dlssg_sm86.dll found")
                        } else {
                            tr(lang, "Falta dlssg_sm86.dll", "Missing dlssg_sm86.dll")
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::pill(ui, tr(lang, "Pasta...", "Folder..."), false).clicked()
                            && let Some(dir) = rfd::FileDialog::new()
                                .set_title(tr(lang, "Selecione a pasta com dlssg_sm86.dll", "Select dlss-int8 folder"))
                                .pick_folder()
                        {
                            app.settings.dlss_int8_dir = Some(dir);
                            changed = true;
                        }
                        if theme::pill(ui, tr(lang, "Abrir pasta", "Open folder"), false).clicked() {
                            let target = crate::deps::dlss_int8_dir(app.settings.dlss_int8_dir.as_deref())
                                .unwrap_or_else(crate::deps::dlss_int8_default_dir);
                            let _ = std::fs::create_dir_all(&target);
                            app.open_folder(&target);
                        }
                    });
                });
            }

            ui.add_space(4.0);
            if theme::toggle(
                ui,
                "MFG Unlocker (Multi-Frame Gen)",
                &mut app.settings.mfg_unlocker,
            )
            .changed()
            {
                changed = true;
                if app.settings.mfg_unlocker
                    && crate::deps::mfg_unlocker_path(app.settings.mfg_unlocker_dll.as_deref()).is_none()
                    && let Some(file) = rfd::FileDialog::new()
                        .set_title(tr(lang, "Escolha a DLL do MFG Unlocker", "Select MFG Unlocker DLL"))
                        .add_filter("DLL", &["dll"])
                        .pick_file()
                {
                    app.settings.mfg_unlocker_dll = Some(file);
                }
            }
            if app.settings.mfg_unlocker {
                let mfg_path = crate::deps::mfg_unlocker_path(app.settings.mfg_unlocker_dll.as_deref());
                ui.horizontal(|ui| {
                    let msg = match &mfg_path {
                        Some(p) => p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("DLL OK")
                            .to_owned(),
                        None => tr(lang, "Selecione a DLL externa", "Select external DLL").to_owned(),
                    };
                    theme::status_dot(
                        ui,
                        if mfg_path.is_some() { theme::MINT } else { theme::ROSE },
                        &msg,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::pill(ui, "DLL...", false).clicked()
                            && let Some(file) = rfd::FileDialog::new()
                                .set_title(tr(lang, "Escolha a DLL do MFG Unlocker", "Select MFG Unlocker DLL"))
                                .add_filter("DLL", &["dll"])
                                .pick_file()
                        {
                            app.settings.mfg_unlocker_dll = Some(file);
                            changed = true;
                        }
                    });
                });
                if app.settings.dlss_int8 != DlssInt8Mode::Off && app.settings.dlss_int8_fg {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Com DLSS INT8 FG ativo, o runtime não carrega o MFG Unlocker (conflito NGX).",
                            "With DLSS INT8 FG enabled, runtime skips MFG Unlocker to avoid NGX conflict.",
                        ))
                        .size(10.5)
                        .color(theme::GOLD),
                    );
                }
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "As escolhas de Upscaler, Escala e Limite de FPS ficam na Home ou em In Game (F10).",
                    "Upscaler, Scale, and FPS Cap are configured on Home or in In Game (F10).",
                ))
                .size(11.0)
                .color(theme::FAINT),
            );
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(190.0);
            theme::card_title(ui, tr(lang, "Apresentação & Shaders", "Presentation & Shaders"));

            ui.horizontal(|ui| {
                ui.label(RichText::new("VSync").size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_vsync")
                        .selected_text(app.settings.vsync.label(lang))
                        .show_ui(ui, |ui| {
                            for v in VSyncMode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.vsync, v, v.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            changed |= theme::toggle(
                ui,
                tr(lang, "Permitir Screen Tearing (DXGI)", "Allow Tearing (DXGI)"),
                &mut app.settings.allow_tearing,
            )
            .changed();

            ui.horizontal(|ui| {
                ui.label(RichText::new("Async Compute").size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_async_compute")
                        .selected_text(app.settings.async_compute.label(lang))
                        .show_ui(ui, |ui| {
                            for a in AsyncComputeMode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.async_compute, a, a.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            ui.horizontal(|ui| {
                ui.label(RichText::new("Ray Tracing (DXR)").size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_ray_tracing")
                        .selected_text(app.settings.ray_tracing.label(lang))
                        .show_ui(ui, |ui| {
                            for r in RayTracingMode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.ray_tracing, r, r.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            ui.horizontal(|ui| {
                ui.label(RichText::new("BVH Fast Trace").size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_rt_fast_trace")
                        .selected_text(app.settings.rt_fast_trace.label(lang))
                        .show_ui(ui, |ui| {
                            for f in RtFastTraceMode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.rt_fast_trace, f, f.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            ui.label(
                RichText::new(tr(
                    lang,
                    "Hardware RT ativa/desativa o ray tracing real (RAFX_RT). Ray Reconstruction (In Game -> Display) muda apenas o denoiser DLSS.",
                    "Hardware RT toggles real GPU ray tracing (RAFX_RT). Ray Reconstruction (In Game -> Display) only switches the DLSS denoiser.",
                ))
                .size(10.5)
                .color(theme::FAINT),
            );

            ui.add_space(4.0);
            let mut bias_on = app.settings.mip_bias_x10.is_some();
            if theme::toggle(
                ui,
                tr(lang, "Override de Mip Bias (RAFX_MIP_BIAS)", "Override Mip Bias (RAFX_MIP_BIAS)"),
                &mut bias_on,
            )
            .changed()
            {
                app.settings.mip_bias_x10 = if bias_on { Some(-5) } else { None };
                changed = true;
            }
            if let Some(bias) = &mut app.settings.mip_bias_x10 {
                let mut f_bias = f32::from(*bias) / 10.0;
                if ui
                    .add(egui::Slider::new(&mut f_bias, -2.0..=1.0).step_by(0.1).text("Bias"))
                    .changed()
                {
                    *bias = (f_bias * 10.0).round() as i8;
                    changed = true;
                }
            }
        });
    });

    if changed {
        app.settings.save();
    }
}

fn show_display(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut changed = false;

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(210.0);
            theme::card_title(ui, tr(lang, "Contador de FPS & Overlay (F9/F10)", "FPS Counter & Overlay (F9/F10)"));

            changed |= theme::toggle(
                ui,
                tr(lang, "Mostrar ao abrir o jogo", "Show on launch"),
                &mut app.settings.perf_visible,
            )
            .changed();

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Posição (F9)", "Corner (F9)")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_perf_corner")
                        .selected_text(app.settings.perf_corner.label(lang))
                        .show_ui(ui, |ui| {
                            for corner in PerfCorner::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.perf_corner, corner, corner.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            changed |= ui
                .add(
                    egui::Slider::new(&mut app.settings.perf_scale, 50..=175)
                        .step_by(25.0)
                        .suffix("%")
                        .text(tr(lang, "Tamanho F9", "F9 scale")),
                )
                .changed();

            changed |= ui
                .add(
                    egui::Slider::new(&mut app.settings.menu_scale, 75..=115)
                        .step_by(5.0)
                        .suffix("%")
                        .text(tr(lang, "Escala menu F10", "F10 menu scale")),
                )
                .changed();

            changed |= ui
                .add(
                    egui::Slider::new(&mut app.settings.perf_opacity, 40..=100)
                        .step_by(5.0)
                        .suffix("%")
                        .text(tr(lang, "Opacidade overlay", "Overlay opacity")),
                )
                .changed();

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "Avisos no topo (VRAM / Memória)", "Top alerts (VRAM / Memory)"))
                        .size(12.5)
                        .color(theme::MUTED),
                );
                let mut cur_alert = match app.settings_ini.get("perf_alerts").to_ascii_lowercase().as_str() {
                    "always" => "always",
                    "off" => "off",
                    _ => "auto",
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (val, lbl) in [
                        ("off", tr(lang, "Desligado", "Off")),
                        ("always", tr(lang, "Sempre", "Always")),
                        ("auto", "Auto"),
                    ] {
                        if theme::segment(ui, lbl, cur_alert == val, 68.0).clicked() && cur_alert != val {
                            cur_alert = val;
                            app.settings_ini.set("perf_alerts", val, crate::ingame::IniSection::Picture);
                            if let Err(e) = app.settings_ini.save() {
                                app.notify(e, true);
                            }
                        }
                    }
                });
            });
            ui.label(
                RichText::new(tr(
                    lang,
                    "Controla o aviso no topo (ex: VRAM over budget). Sincronizado com In Game / F10 -> Perf alerts.",
                    "Controls the top warning banner (e.g. VRAM over budget). Synced with In Game / F10 -> Perf alerts.",
                ))
                .size(10.5)
                .color(theme::FAINT),
            );

            ui.add_space(10.0);
            theme::section(ui, tr(lang, "Conquistas Xbox (Pop-up)", "Xbox Achievements (Pop-up)"));
            changed |= theme::toggle(
                ui,
                tr(lang, "Exibir pop-up ao desbloquear", "Show popup on unlock"),
                &mut app.settings.achievement_popups,
            )
            .changed();
            changed |= theme::toggle(
                ui,
                tr(lang, "Som estilo Xbox ao desbloquear", "Play Xbox unlock chime"),
                &mut app.settings.achievement_sound,
            )
            .changed();
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Posição do pop-up", "Popup position")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_ach_pos")
                        .selected_text(app.settings.achievement_pos.label(lang))
                        .show_ui(ui, |ui| {
                            for pos in AchievementPosition::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.achievement_pos, pos, pos.label(lang))
                                    .changed();
                            }
                        });
                });
            });
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(210.0);
            theme::card_title(ui, tr(lang, "Tela, Ultrawide & HDR", "Screen, Ultrawide & HDR"));

            changed |= theme::toggle(
                ui,
                tr(lang, "Patches Ultrawide / Qualquer Resolução", "Ultrawide / Any-Resolution patches"),
                &mut app.settings.ultrawide,
            )
            .changed();

            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Teto HDR Max Nits (0 = automático pelo Windows)",
                    "HDR Max Nits override (0 = Windows auto)",
                ))
                .size(12.0)
                .color(theme::MUTED),
            );
            changed |= ui
                .add(egui::Slider::new(&mut app.settings.hdr_max_nits, 0..=4000).step_by(50.0).suffix(" nits"))
                .changed();

            ui.add_space(10.0);
            theme::section(ui, tr(lang, "Atalhos dentro do jogo", "In-game hotkeys"));
            theme::info_row(ui, "F9", tr(lang, "alternar painel de performance", "toggle performance overlay"));
            theme::info_row(ui, "F10", tr(lang, "abrir menu visual do Rafx", "open Rafx visual menu"));
            theme::info_row(ui, "F7", tr(lang, "alternar primeira pessoa", "toggle first-person camera"));
            theme::info_row(ui, "Alt+Enter", tr(lang, "borda / janela", "borderless / windowed"));
        });
    });

    if changed {
        app.settings.save();
        app.sync_start_to_ini();
    }
}

fn show_controls(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut changed = false;

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(210.0);
            theme::card_title(ui, "PlayStation DualSense");

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Modo DualSense", "DualSense mode")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_ds_mode")
                        .selected_text(app.settings.dualsense_mode.label(lang))
                        .show_ui(ui, |ui| {
                            for m in DualSenseMode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.dualsense_mode, m, m.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            changed |= theme::toggle(
                ui,
                tr(lang, "Gatilhos adaptativos (R2/L2)", "Adaptive triggers (R2/L2)"),
                &mut app.settings.ds_triggers,
            )
            .changed();

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Força dos gatilhos", "Trigger strength")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_ds_strength")
                        .selected_text(app.settings.ds_trigger_strength.label(lang))
                        .show_ui(ui, |ui| {
                            for s in TriggerStrength::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.ds_trigger_strength, s, s.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            changed |= theme::toggle(
                ui,
                tr(lang, "Vibração nos gatilhos", "Trigger rumble"),
                &mut app.settings.ds_trigger_rumble,
            )
            .changed();
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(210.0);
            theme::card_title(ui, tr(lang, "Haptics, Barra de Luz & Touchpad", "Haptics, Lightbar & Touchpad"));

            changed |= theme::toggle(
                ui,
                tr(lang, "Áudio háptico DualSense", "DualSense audio haptics"),
                &mut app.settings.ds_haptics,
            )
            .changed();

            let mut gain = app.settings.haptics_gain_db as i32;
            if ui
                .add(
                    egui::Slider::new(&mut gain, -12..=12)
                        .suffix(" dB")
                        .text(tr(lang, "Ganho háptico", "Haptics gain")),
                )
                .changed()
            {
                app.settings.haptics_gain_db = gain as i8;
                changed = true;
            }

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Cor da barra de luz", "Lightbar mode")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_ds_lightbar")
                        .selected_text(app.settings.ds_lightbar.label(lang))
                        .show_ui(ui, |ui| {
                            for l in LightbarMode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.ds_lightbar, l, l.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            ui.horizontal(|ui| {
                ui.label(RichText::new("Touchpad").size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_ds_touchpad")
                        .selected_text(app.settings.ds_touchpad.label(lang))
                        .show_ui(ui, |ui| {
                            for t in TouchpadMode::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.ds_touchpad, t, t.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Dica: no modo Auto da Home, mover o mouse ou apertar teclas troca os ícones na hora sem reiniciar.",
                    "Tip: with Input set to Auto on Home, moving mouse or keys switches prompts live without restart.",
                ))
                .size(11.0)
                .color(theme::FAINT),
            );
        });
    });

    if changed {
        app.settings.save();
    }
}

fn show_game(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut changed = false;

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(180.0);
            theme::card_title(ui, tr(lang, "Idioma do jogo & Correções", "Game Language & Fixes"));

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Idioma dentro do jogo", "In-game language")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_game_lang")
                        .selected_text(app.settings.game_language.label(lang))
                        .width(175.0)
                        .show_ui(ui, |ui| {
                            for g in GameLanguage::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.game_language, g, g.label(lang))
                                    .changed();
                            }
                        });
                });
            });

            changed |= theme::toggle(
                ui,
                tr(lang, "Correção de clima (RAFX_WEATHER_FIX)", "Weather height/rain fix"),
                &mut app.settings.weather_fix,
            )
            .changed();
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(180.0);
            theme::card_title(ui, tr(lang, "Conteúdo adicional (DLC)", "Additional Content"));
            changed |= theme::toggle(
                ui,
                tr(lang, "Ativar Ultimate Edition", "Enable Ultimate Edition"),
                &mut app.settings.ultimate_edition,
            )
            .changed();
            changed |= theme::toggle(
                ui,
                tr(lang, "Ativar Vice City Pack", "Enable Vice City Pack"),
                &mut app.settings.vice_city_pack,
            )
            .changed();
            ui.add_space(4.0);
            theme::info_row(ui, "Ultimate Edition", "9PN4LLBR8RCH");
            theme::info_row(ui, "Vice City Pack", "9PLVSSH8849X");
        });
    });

    ui.add_space(12.0);

    theme::card(ui, |ui| {
        theme::card_title(ui, tr(lang, "Pastas & Armazenamento", "Storage & Paths"));
        let base = crate::settings::base_dir();
        theme::info_row(ui, tr(lang, "Pasta do Rafx", "Rafx folder"), &base.display().to_string());
        theme::info_row(
            ui,
            tr(lang, "Cache de shaders", "Shader cache"),
            &app.cache_bytes
                .map(human_size)
                .unwrap_or_else(|| tr(lang, "calculando...", "calculating...").to_owned()),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if theme::pill(ui, tr(lang, "Abrir pasta do diagnóstico", "Open diagnostics folder"), false).clicked() {
                let _ = std::fs::create_dir_all(&base);
                app.open_folder(&base);
            }
            if theme::pill(ui, tr(lang, "Abrir logs", "Open logs"), false).clicked() {
                let logs = base.join("logs");
                let _ = std::fs::create_dir_all(&logs);
                app.open_folder(&logs);
            }
            if theme::pill(ui, tr(lang, "Limpar cache", "Clear cache"), false).clicked() {
                app.confirm_clear = true;
            }
            if theme::pill(ui, tr(lang, "Restaurar settings.ini", "Reset settings.ini"), false).clicked() {
                app.confirm_reset = true;
            }
        });
    });

    if changed {
        app.settings.save();
    }
}

fn show_launcher(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut changed = false;

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(195.0);
            theme::card_title(ui, tr(lang, "Idioma & Janela do Launcher", "Launcher Language & Window"));

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Idioma do launcher", "Launcher language")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut picked = app.settings.language;
                    egui::ComboBox::from_id_salt("cfg_launcher_lang")
                        .selected_text(picked.picker_label())
                        .width(205.0)
                        .show_ui(ui, |ui| {
                            for candidate in Language::ALL {
                                ui.selectable_value(&mut picked, candidate, candidate.picker_label());
                            }
                        });
                    if picked != app.settings.language {
                        app.settings.language = picked;
                        theme::install_fonts(ui.ctx(), picked.needs_eager_system_fonts());
                        changed = true;
                    }
                });
            });

            changed |= theme::toggle(
                ui,
                tr(lang, "Minimizar launcher ao abrir o jogo", "Auto-minimize on game launch"),
                &mut app.settings.auto_minimize,
            )
            .changed();
            changed |= theme::toggle(
                ui,
                tr(lang, "Lembrar tamanho da janela", "Remember window size"),
                &mut app.settings.remember_window,
            )
            .changed();
            changed |= theme::toggle(
                ui,
                tr(lang, "Estrelas animadas no fundo", "Sparkles backdrop"),
                &mut app.settings.sparkles_enabled,
            )
            .changed();

            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Destaque visual", "Accent tint")).size(12.5).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_accent_tint")
                        .selected_text(app.settings.accent_tint.label())
                        .show_ui(ui, |ui| {
                            for tint in AccentTint::ALL {
                                changed |= ui
                                    .selectable_value(&mut app.settings.accent_tint, tint, tint.label())
                                    .changed();
                            }
                        });
                });
            });

            ui.add_space(6.0);
            if theme::pill(
                ui,
                tr(lang, "Criar atalho na Área de Trabalho", "Create Desktop Shortcut"),
                false,
            )
            .clicked()
            {
                app.create_desktop_shortcut();
            }
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(195.0);
            theme::card_title(ui, tr(lang, "Atualizações (GitHub)", "Updates (GitHub)"));

            theme::info_row(ui, tr(lang, "Versão atual", "Current version"), updater::CURRENT_VERSION);
            theme::info_row(ui, tr(lang, "Repositório", "Repository"), updater::REPO_SLUG);

            if let Some(status) = &app.update_status_note {
                ui.add_space(4.0);
                ui.label(RichText::new(status).size(12.0).color(theme::LAVENDER));
            }

            if let Some(release) = app.available_update.clone() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    theme::chip(
                        ui,
                        &format!("{} v{}", tr(lang, "Disponível", "Available"), release.version),
                        theme::MINT,
                    );
                    if !release.name.is_empty() && release.name != release.tag {
                        ui.label(RichText::new(&release.name).size(11.5).color(theme::TEXT));
                    }
                    if release.asset_size > 0 {
                        ui.label(
                            RichText::new(format!("{:.1} MB", release.asset_size as f64 / (1024.0 * 1024.0)))
                                .size(11.0)
                                .color(theme::FAINT),
                        );
                    }
                    if !release.published_at.is_empty() {
                        let date = release.published_at.get(..10).unwrap_or(&release.published_at);
                        ui.label(RichText::new(date).size(11.0).color(theme::FAINT));
                    }
                });
                if !release.notes.trim().is_empty() {
                    let preview: String = release.notes.lines().take(3).collect::<Vec<_>>().join(" • ");
                    ui.label(RichText::new(preview).size(11.0).color(theme::MUTED));
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::pill_state(
                        ui,
                        if app.update_installing {
                            tr(lang, "Instalando...", "Installing...")
                        } else {
                            tr(lang, "Baixar e reiniciar", "Download & restart")
                        },
                        true,
                        None,
                        !app.update_installing,
                    )
                    .clicked()
                    {
                        app.start_update_install(release.clone());
                    }
                    if !release.html_url.is_empty()
                        && theme::pill(ui, tr(lang, "Ver notas", "View release"), false).clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(release.html_url));
                    }
                });
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if theme::pill_state(
                    ui,
                    if app.update_checking {
                        tr(lang, "Verificando...", "Checking...")
                    } else {
                        tr(lang, "Verificar atualizações", "Check for updates")
                    },
                    false,
                    None,
                    !app.update_checking && !app.update_installing,
                )
                .clicked()
                {
                    app.check_for_updates();
                }
                if theme::pill(ui, "GitHub Releases", false).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(updater::RELEASES_PAGE));
                }
            });
        });
    });

    ui.add_space(12.0);

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(130.0);
            theme::card_title(ui, "Discord Rich Presence");
            if theme::toggle(
                ui,
                tr(lang, "Mostrar o Rafx no Discord", "Show Rafx on Discord"),
                &mut app.settings.discord,
            )
            .changed()
            {
                changed = true;
                app.refresh_discord();
            }
            ui.add_space(4.0);
            ui.label(RichText::new(crate::settings::REPO_URL).size(10.5).color(theme::LAVENDER));
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(130.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                theme::paint_image(ui, rect, app.kuromi.texture(false));
                ui.vertical(|ui| {
                    ui.label(RichText::new("Rafx").font(theme::display(24.0)).color(theme::TEXT));
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION"), " · Windows"))
                            .size(10.5)
                            .color(theme::MUTED),
                    );
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Kuromi é uma personagem da Sanrio. GPL-3.0-or-later.",
                    "Kuromi is a character by Sanrio. GPL-3.0-or-later.",
                ))
                .size(10.5)
                .color(theme::FAINT),
            );
        });
    });

    if changed {
        theme::set_appearance(app.settings.accent_tint, app.settings.sparkles_enabled);
        app.settings.save();
        app.refresh_discord();
    }
}

fn show_advanced(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut changed = false;

    ui.columns(2, |cols| {
        theme::card(&mut cols[0], |ui| {
            ui.set_min_height(210.0);
            theme::card_title(ui, tr(lang, "Threads de CPU", "CPU Threads"));
            theme::section(
                ui,
                tr(lang, "Threads da compilação de shaders", "Shader compilation threads"),
            );
            ui.horizontal(|ui| {
                let gaps = ui.spacing().item_spacing.x * 4.0;
                let width = ((ui.available_width() - gaps) / 5.0).max(48.0);
                for choice in [
                    CompileThreads::Auto,
                    CompileThreads::Low,
                    CompileThreads::Medium,
                    CompileThreads::High,
                    CompileThreads::Max,
                ] {
                    if theme::segment(ui, choice.label(lang), app.settings.compile_threads == choice, width).clicked() {
                        app.settings.compile_threads = choice;
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            theme::section(ui, tr(lang, "Threads de gravação do jogo", "Game recording threads"));
            ui.horizontal(|ui| {
                let gaps = ui.spacing().item_spacing.x * 4.0;
                let width = ((ui.available_width() - gaps) / 5.0).max(48.0);
                for choice in [
                    RecordThreads::Auto,
                    RecordThreads::Five,
                    RecordThreads::Six,
                    RecordThreads::Seven,
                    RecordThreads::Eight,
                ] {
                    if theme::segment(ui, choice.label(lang), app.settings.record_threads == choice, width).clicked() {
                        app.settings.record_threads = choice;
                        changed = true;
                    }
                }
            });
        });

        theme::card(&mut cols[1], |ui| {
            ui.set_min_height(210.0);
            theme::card_title(ui, tr(lang, "Runtime & Memória", "Runtime & Memory"));

            changed |= theme::toggle(
                ui,
                tr(lang, "Compilação sob demanda (Lazy pipelines)", "Lazy pipeline compilation"),
                &mut app.settings.lazy_pipelines,
            )
            .changed();
            changed |= theme::toggle(
                ui,
                tr(lang, "Diagnóstico GPU DRED", "GPU DRED diagnostics"),
                &mut app.settings.gpu_dred,
            )
            .changed();

            ui.add_space(6.0);
            let mips_text = if app.settings.kept_mips_mb == 0 {
                tr(lang, "Auto", "Auto").to_owned()
            } else {
                format!("{} MB", app.settings.kept_mips_mb)
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("Kept mips budget (MB)").size(12.0).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_kept_mips")
                        .selected_text(mips_text)
                        .show_ui(ui, |ui| {
                            for v in [0, 512, 1024, 1536, 2048, 3072, 4096] {
                                let label = if v == 0 { tr(lang, "Auto", "Auto").to_owned() } else { format!("{v} MB") };
                                changed |= ui
                                    .selectable_value(&mut app.settings.kept_mips_mb, v, label)
                                    .changed();
                            }
                        });
                });
            });

            let ds_text = if app.settings.dstorage_cache_gb == 0 {
                tr(lang, "Auto", "Auto").to_owned()
            } else {
                format!("{} GB", app.settings.dstorage_cache_gb)
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("DirectStorage cache (GB)").size(12.0).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("cfg_dstorage_gb")
                        .selected_text(ds_text)
                        .show_ui(ui, |ui| {
                            for v in [0, 2, 4, 8, 16, 32] {
                                let label = if v == 0 { tr(lang, "Auto", "Auto").to_owned() } else { format!("{v} GB") };
                                changed |= ui
                                    .selectable_value(&mut app.settings.dstorage_cache_gb, v, label)
                                    .changed();
                            }
                        });
                });
            });
        });
    });

    if changed {
        app.settings.save();
    }
}
