//! Pre-launch In-Game configurator: lets the user inspect and configure every
//! option and keybind from the F10 overlay before starting the game.

use eframe::egui::{self, RichText};

use crate::app::RafxApp;
use crate::i18n::tr;
use crate::ingame::{
    AIM_SENS_STEPS, EffectTiming, GAME_SETTINGS, InGameTab, KEYBIND_CONTROLS, STICK_SENS_STEPS,
    home_env_override_active,
};
use crate::theme;

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;

    // Handle active keybind capture modal/banner cleanly at top of frame.
    if let Some(control_key) = app.rebind_capture.clone() {
        let mut finish: Option<Option<&'static str>> = None;
        let mut cancel = false;
        ui.input(|i| {
            for ev in &i.events {
                match ev {
                    egui::Event::Key { key, pressed: true, .. } => {
                        if *key == egui::Key::Escape {
                            cancel = true;
                        } else if *key == egui::Key::Delete {
                            finish = Some(None);
                        } else if let Some(tok) = crate::ingame::egui_key_to_mnk_token(*key) {
                            finish = Some(Some(tok));
                        }
                    }
                    egui::Event::PointerButton { button, pressed: true, .. } => {
                        let tok = match button {
                            egui::PointerButton::Primary => Some("Mouse1"),
                            egui::PointerButton::Secondary => Some("Mouse2"),
                            egui::PointerButton::Middle => Some("Mouse3"),
                            egui::PointerButton::Extra1 => Some("Mouse4"),
                            egui::PointerButton::Extra2 => Some("Mouse5"),
                        };
                        if let Some(tok) = tok {
                            finish = Some(Some(tok));
                        }
                    }
                    _ => {}
                }
            }
            if finish.is_none() && !cancel {
                if i.modifiers.shift {
                    finish = Some(Some("Shift"));
                } else if i.modifiers.ctrl {
                    finish = Some(Some("Ctrl"));
                } else if i.modifiers.alt {
                    finish = Some(Some("Alt"));
                }
            }
        });
        if cancel {
            app.rebind_capture = None;
        } else if let Some(new_val) = finish {
            let val = new_val.unwrap_or("none");
            app.bindings_ini.set(&control_key, val);
            if let Err(e) = app.bindings_ini.save() {
                app.notify(e, true);
            } else {
                app.notify(format!("{control_key} -> {val}"), false);
            }
            app.rebind_capture = None;
        }
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr(lang, "In Game (F10)", "In Game (F10)"))
                .font(theme::display(32.0))
                .color(theme::TEXT),
        );
        theme::chip(
            ui,
            tr(lang, "Pré-configuração F10", "Pre-launch F10"),
            theme::LAVENDER,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::pill(ui, tr(lang, "Recarregar", "Reload"), false).clicked() {
                app.reload_ingame_configs();
            }
            if theme::pill(ui, tr(lang, "Abrir pasta data", "Open data"), false).clicked() {
                if let Some(parent) = app.settings_ini.path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                    app.open_folder(parent);
                }
            }
        });
    });
    ui.add_space(6.0);

    // Sub-tabs row matching F10 categories
    ui.horizontal_wrapped(|ui| {
        for tab in InGameTab::ALL {
            let label = tab.label(lang);
            let width = (label.chars().count() as f32 * 8.2 + 28.0).max(112.0);
            if theme::segment(ui, label, app.ingame_tab == tab, width).clicked() {
                app.ingame_tab = tab;
            }
        }
    });
    ui.add_space(8.0);

    // Search + filter + presets toolbar
    theme::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr(lang, "Buscar:", "Search:")).size(12.5).color(theme::MUTED));
            ui.add(
                egui::TextEdit::singleline(&mut app.ingame_search)
                    .desired_width(210.0)
                    .hint_text(tr(lang, "filtrar opções...", "filter settings...")),
            );
            theme::toggle(
                ui,
                tr(lang, "Somente modificados", "Modified only"),
                &mut app.ingame_modified_only,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if app.ingame_tab == InGameTab::Keybinds {
                    if theme::pill(
                        ui,
                        tr(lang, "Restaurar teclas padrão", "Reset keybinds"),
                        false,
                    )
                    .clicked()
                    {
                        if let Err(e) = app.bindings_ini.reset_defaults() {
                            app.notify(e, true);
                        } else {
                            app.notify(tr(lang, "Controles restaurados.", "Controls reset."), false);
                        }
                    }
                } else {
                    if theme::pill(ui, tr(lang, "Zerar tudo", "Reset all"), false).clicked() {
                        app.settings_ini.reset_all_to_default();
                        if let Err(e) = app.settings_ini.save() {
                            app.notify(e, true);
                        } else {
                            app.sync_ini_to_launcher();
                            app.notify(tr(lang, "Todas as opções voltaram ao padrão.", "All options reset to default."), false);
                        }
                    }
                    if theme::pill(ui, tr(lang, "Zerar aba", "Reset tab"), false).clicked() {
                        app.settings_ini.reset_tab(app.ingame_tab);
                        if let Err(e) = app.settings_ini.save() {
                            app.notify(e, true);
                        } else {
                            app.sync_ini_to_launcher();
                            app.notify(tr(lang, "Aba restaurada para default.", "Tab reset to default."), false);
                        }
                    }
                    if app.settings_ini.has_preset_backup
                        && theme::pill(ui, tr(lang, "Desfazer preset", "Undo preset"), false).clicked()
                    {
                        match app.settings_ini.restore_preset_backup() {
                            Ok(()) => {
                                app.sync_ini_to_launcher();
                                app.notify(tr(lang, "Preset desfeito.", "Preset restored."), false);
                            }
                            Err(e) => app.notify(e, true),
                        }
                    }
                    if theme::pill(ui, "RT 8 GB", false).clicked() {
                        match app.settings_ini.apply_preset_rt_optimized() {
                            Ok(()) => {
                                app.sync_ini_to_launcher();
                                app.notify(
                                    tr(lang, "Preset RT 8 GB aplicado.", "RT 8 GB preset applied."),
                                    false,
                                );
                            }
                            Err(e) => app.notify(e, true),
                        }
                    }
                    if theme::pill(ui, "Balanced", false).clicked() {
                        match app.settings_ini.apply_preset_balanced() {
                            Ok(()) => {
                                app.sync_ini_to_launcher();
                                app.notify("Balanced preset applied.", false);
                            }
                            Err(e) => app.notify(e, true),
                        }
                    }
                    if theme::pill(ui, "PS5 Pro Preset", true).clicked() {
                        match app.settings_ini.apply_preset_ps5_pro() {
                            Ok(()) => {
                                app.sync_ini_to_launcher();
                                app.notify("PS5 Pro preset applied.", false);
                            }
                            Err(e) => app.notify(e, true),
                        }
                    }
                }
            });
        });
    });

    ui.add_space(10.0);

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if app.ingame_tab == InGameTab::Display {
            show_overlay_layout_card(app, ui);
            ui.add_space(10.0);
        }

        if app.ingame_tab == InGameTab::Controls {
            show_bindings_controls(app, ui);
            ui.add_space(10.0);
        }

        if app.ingame_tab == InGameTab::Keybinds {
            show_keybinds(app, ui);
            return;
        }

        let query = app.ingame_search.trim().to_ascii_lowercase();
        let tab = app.ingame_tab;
        let mod_only = app.ingame_modified_only;
        let mut changed = false;

        let filtered: Vec<_> = GAME_SETTINGS
            .iter()
            .filter(|m| m.tab == tab)
            .filter(|m| !mod_only || app.settings_ini.is_modified(m.key))
            .filter(|m| {
                query.is_empty()
                    || m.key.to_ascii_lowercase().contains(&query)
                    || m.label.to_ascii_lowercase().contains(&query)
                    || m.about.to_ascii_lowercase().contains(&query)
            })
            .collect();

        if filtered.is_empty() && tab != InGameTab::Controls {
            theme::card(ui, |ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Nenhuma opção encontrada com este filtro.",
                        "No settings match the current filter.",
                    ))
                    .size(13.0)
                    .color(theme::MUTED),
                );
            });
            return;
        }

        for meta in filtered {
            let current = app.settings_ini.get(meta.key).to_owned();
            let modified = app.settings_ini.is_modified(meta.key);
            let env_locked = home_env_override_active(meta.key, &app.settings);

            theme::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(meta.label)
                                    .size(13.5)
                                    .color(if modified { theme::accent() } else { theme::TEXT })
                                    .strong(),
                            );
                            theme::chip(
                                ui,
                                meta.timing.badge(lang),
                                match meta.timing {
                                    EffectTiming::Now => theme::MINT,
                                    EffectTiming::Reset => theme::LAVENDER,
                                    EffectTiming::Start => theme::GOLD,
                                },
                            );
                            if env_locked {
                                theme::chip(
                                    ui,
                                    meta.env_override.unwrap_or_else(|| tr(lang, "Override da Home", "Home override")),
                                    theme::ROSE,
                                );
                            }
                        });
                        ui.label(RichText::new(meta.about).size(11.5).color(theme::MUTED));
                        ui.label(
                            RichText::new(meta.key)
                                .monospace()
                                .size(10.0)
                                .color(theme::FAINT),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut picked = current.clone();
                        egui::ComboBox::from_id_salt(("ingame_opt", meta.key))
                            .selected_text(&picked)
                            .width(155.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut picked, "default".to_owned(), "default");
                                for choice in meta.choices {
                                    ui.selectable_value(
                                        &mut picked,
                                        (*choice).to_owned(),
                                        *choice,
                                    );
                                }
                            });
                        if picked != current {
                            app.settings_ini.set(meta.key, &picked, meta.section);
                            changed = true;
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }

        if changed {
            if let Err(e) = app.settings_ini.save() {
                app.notify(e, true);
            } else {
                app.sync_ini_to_launcher();
            }
        }
    });
}

fn show_overlay_layout_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut overlay_changed = false;
    theme::card(ui, |ui| {
        theme::card_title(
            ui,
            tr(lang, "Overlay (F9 / F10 — Sincronizado com o F10)", "Overlay Layout (Synced with F10)"),
        );
        ui.columns(3, |cols| {
            cols[0].horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Posição (F9)", "Corner (F9)")).size(12.5).color(theme::MUTED));
                egui::ComboBox::from_id_salt("ig_overlay_corner")
                    .selected_text(app.settings.perf_corner.label(lang))
                    .show_ui(ui, |ui| {
                        for corner in crate::settings::PerfCorner::ALL {
                            overlay_changed |= ui
                                .selectable_value(&mut app.settings.perf_corner, corner, corner.label(lang))
                                .changed();
                        }
                    });
            });
            overlay_changed |= cols[1]
                .add(
                    egui::Slider::new(&mut app.settings.menu_scale, 75..=115)
                        .step_by(5.0)
                        .suffix("%")
                        .text(tr(lang, "Escala menu F10", "F10 menu scale")),
                )
                .changed();
            overlay_changed |= cols[2]
                .add(
                    egui::Slider::new(&mut app.settings.perf_opacity, 40..=100)
                        .step_by(5.0)
                        .suffix("%")
                        .text(tr(lang, "Opacidade overlay", "Overlay opacity")),
                )
                .changed();
        });
    });
    if overlay_changed {
        app.settings.save();
        app.sync_start_to_ini();
    }
}

fn show_bindings_controls(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let mut changed = false;

    theme::card(ui, |ui| {
        theme::card_title(
            ui,
            tr(lang, "Mouse & Teclado / Assistência (bindings.ini)", "Mouse & Keyboard / Assists (bindings.ini)"),
        );
        ui.columns(2, |cols| {
            let mut native_aim = app.bindings_ini.get_bool("NativeAim", true);
            if theme::toggle(&mut cols[0], "Native Aim (mouselook)", &mut native_aim).changed() {
                app.bindings_ini.set_bool("NativeAim", native_aim);
                changed = true;
            }
            let mut invert_y = app.bindings_ini.get_bool("InvertY", false);
            if theme::toggle(&mut cols[0], tr(lang, "Inverter eixo Y", "Invert Y"), &mut invert_y).changed() {
                app.bindings_ini.set_bool("InvertY", invert_y);
                changed = true;
            }
            let mut menu_mouse = app.bindings_ini.get_bool("MenuMouse", true);
            if theme::toggle(&mut cols[0], tr(lang, "Mouse nos menus e mapa", "Menu & map cursor"), &mut menu_mouse).changed() {
                app.bindings_ini.set_bool("MenuMouse", menu_mouse);
                changed = true;
            }
            let mut kbd_drive = app.bindings_ini.get_bool("KeyboardDriving", true);
            if theme::toggle(&mut cols[1], tr(lang, "Dirigir no teclado (WASD)", "Keyboard driving (WASD)"), &mut kbd_drive).changed() {
                app.bindings_ini.set_bool("KeyboardDriving", kbd_drive);
                changed = true;
            }
            let mut native_actions = app.bindings_ini.get_bool("NativeActions", true);
            if theme::toggle(&mut cols[1], tr(lang, "Ações nativas PC (H/G/X)", "Native PC actions (H/G/X)"), &mut native_actions).changed() {
                app.bindings_ini.set_bool("NativeActions", native_actions);
                changed = true;
            }
            let mut wheel_switch = app.bindings_ini.get_bool("WheelWeaponSwitch", true);
            if theme::toggle(&mut cols[1], tr(lang, "Trocar arma com scroll", "Mouse wheel weapon switch"), &mut wheel_switch).changed() {
                app.bindings_ini.set_bool("WheelWeaponSwitch", wheel_switch);
                changed = true;
            }
        });

        ui.add_space(8.0);
        ui.columns(2, |cols| {
            let aim_cur = app.bindings_ini.get_f32("AimSensitivity", 0.0015);
            let mut aim_pick = format!("{aim_cur:.4}");
            cols[0].horizontal(|ui| {
                ui.label(RichText::new("AimSensitivity").size(12.5).color(theme::MUTED));
                egui::ComboBox::from_id_salt("bind_aim_sens")
                    .selected_text(&aim_pick)
                    .show_ui(ui, |ui| {
                        for v in AIM_SENS_STEPS {
                            let s = format!("{v:.4}");
                            ui.selectable_value(&mut aim_pick, s.clone(), s);
                        }
                    });
            });
            if aim_pick != format!("{aim_cur:.4}") {
                app.bindings_ini.set("AimSensitivity", &aim_pick);
                changed = true;
            }

            let stick_cur = app.bindings_ini.get_f32("Sensitivity", 0.135);
            let mut stick_pick = format!("{stick_cur:.3}");
            cols[0].horizontal(|ui| {
                ui.label(RichText::new("Keyboard Look Sensitivity").size(12.5).color(theme::MUTED));
                egui::ComboBox::from_id_salt("bind_stick_sens")
                    .selected_text(&stick_pick)
                    .show_ui(ui, |ui| {
                        for v in STICK_SENS_STEPS {
                            let s = format!("{v:.3}");
                            ui.selectable_value(&mut stick_pick, s.clone(), s);
                        }
                    });
            });
            if stick_pick != format!("{stick_cur:.3}") {
                app.bindings_ini.set("Sensitivity", &stick_pick);
                changed = true;
            }

            let cur_sprint = app.bindings_ini.get_str("SprintMode", "tap").to_owned();
            let mut pick_sprint = cur_sprint.clone();
            cols[1].horizontal(|ui| {
                ui.label(RichText::new("SprintMode").size(12.5).color(theme::MUTED));
                egui::ComboBox::from_id_salt("bind_sprint_mode")
                    .selected_text(&pick_sprint)
                    .show_ui(ui, |ui| {
                        for m in ["tap", "holda", "click", "hold"] {
                            ui.selectable_value(&mut pick_sprint, m.to_owned(), m);
                        }
                    });
            });
            if pick_sprint != cur_sprint {
                app.bindings_ini.set("SprintMode", &pick_sprint);
                changed = true;
            }

            let cur_ac = app.bindings_ini.get_str("VehicleAutoCenter", "auto").to_owned();
            let mut pick_ac = cur_ac.clone();
            cols[1].horizontal(|ui| {
                ui.label(RichText::new("VehicleAutoCenter").size(12.5).color(theme::MUTED));
                egui::ComboBox::from_id_salt("bind_auto_center")
                    .selected_text(&pick_ac)
                    .show_ui(ui, |ui| {
                        for m in ["off", "auto", "on"] {
                            ui.selectable_value(&mut pick_ac, m.to_owned(), m);
                        }
                    });
            });
            if pick_ac != cur_ac {
                app.bindings_ini.set("VehicleAutoCenter", &pick_ac);
                changed = true;
            }

            let cur_prompts = app.bindings_ini.get_str("Prompts", "auto").to_owned();
            let mut pick_prompts = cur_prompts.clone();
            cols[0].horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "Ícones dos botões (Prompts)", "Button icons (Prompts)"))
                        .size(12.5)
                        .color(theme::MUTED),
                );
                egui::ComboBox::from_id_salt("bind_prompts")
                    .selected_text(&pick_prompts)
                    .show_ui(ui, |ui| {
                        for m in ["auto", "keys", "xbox", "playstation"] {
                            ui.selectable_value(&mut pick_prompts, m.to_owned(), m);
                        }
                    });
                if home_env_override_active("Prompts", &app.settings) {
                    theme::chip(ui, "Override (Home)", theme::ROSE);
                }
            });
            if pick_prompts != cur_prompts {
                app.bindings_ini.set("Prompts", &pick_prompts);
                changed = true;
            }
        });
    });

    if changed {
        if let Err(e) = app.bindings_ini.save() {
            app.notify(e, true);
        } else {
            app.sync_ini_to_launcher();
        }
    }
}

fn show_keybinds(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let query = app.ingame_search.trim().to_ascii_lowercase();

    for meta in KEYBIND_CONTROLS {
        if !query.is_empty()
            && !meta.key.to_ascii_lowercase().contains(&query)
            && !meta.label.to_ascii_lowercase().contains(&query)
            && !meta.about.to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        let current = app.bindings_ini.get_str(meta.key, meta.default_text).to_owned();
        let capturing = app.rebind_capture.as_deref() == Some(meta.key);

        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(meta.label).size(13.5).color(theme::TEXT).strong());
                    ui.label(RichText::new(meta.about).size(11.5).color(theme::MUTED));
                    ui.label(
                        RichText::new(format!("{} (default: {})", meta.key, meta.default_text))
                            .monospace()
                            .size(10.0)
                            .color(theme::FAINT),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn_label = if capturing {
                        tr(lang, "Pressione tecla/mouse... (Esc)", "Press key/mouse... (Esc)").to_owned()
                    } else {
                        current
                    };
                    if theme::pill(ui, &btn_label, capturing).clicked() {
                        app.rebind_capture = if capturing {
                            None
                        } else {
                            Some(meta.key.to_owned())
                        };
                    }
                    if theme::pill(ui, "Reset", false).clicked() {
                        app.bindings_ini.set(meta.key, meta.default_text);
                        if let Err(e) = app.bindings_ini.save() {
                            app.notify(e, true);
                        }
                    }
                });
            });
        });
        ui.add_space(6.0);
    }
}
