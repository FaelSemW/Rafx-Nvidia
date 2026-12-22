//! Info & Xbox Achievements screen: real session/total playtime, completion
//! progress bar, filterable catalog of all 54 game achievements, and live
//! Xbox toast + sound tester.

use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke, pos2, vec2};

use crate::achievements::{self, AchievementFilter};
use crate::app::RafxApp;
use crate::i18n::tr;
use crate::runner::RunKind;
use crate::{saves, theme};

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;

    let unlocked_xbox = achievements::ALL[1..]
        .iter()
        .filter(|def| {
            app.info_state
                .progress
                .get(&def.xbox_id)
                .is_some_and(|p| p.unlocked)
        })
        .count();
    let platinum_unlocked = app
        .info_state
        .progress
        .get(&1000)
        .is_some_and(|p| p.unlocked);
    let completion_frac = unlocked_xbox as f32 / achievements::TOTAL_XBOX as f32;

    let live_secs = app
        .runner
        .as_ref()
        .filter(|r| r.kind == RunKind::Play)
        .map_or(0, |r| r.elapsed().as_secs());
    let extra_unsaved = live_secs.saturating_sub(app.info_state.stats.last_session_secs);
    let total_playtime = app.info_state.stats.total_playtime_secs.saturating_add(extra_unsaved);
    let session_shown = live_secs.max(app.info_state.stats.last_session_secs);

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr(lang, "Informações & Conquistas", "Info & Achievements"))
                .font(theme::display(32.0))
                .color(theme::TEXT),
        );
        theme::chip(
            ui,
            &format!("{unlocked_xbox} / {}", achievements::TOTAL_XBOX),
            if unlocked_xbox == achievements::TOTAL_XBOX {
                theme::GOLD
            } else {
                theme::MINT
            },
        );
        if platinum_unlocked {
            theme::chip(ui, "100% Platinum", theme::GOLD);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::pill(
                ui,
                tr(lang, "Testar Pop-up Xbox", "Test Xbox Popup"),
                true,
            )
            .clicked()
            {
                app.xbox_preview = Some(achievements::trigger_preview(
                    lang,
                    app.settings.achievement_pos,
                    app.settings.achievement_sound,
                ));
            }
            if theme::pill(ui, tr(lang, "Atualizar", "Refresh"), false).clicked() {
                app.refresh_info();
            }
            if theme::pill(ui, tr(lang, "Abrir pasta", "Open folder"), false).clicked() {
                let _ = std::fs::create_dir_all(&app.info_state.data_dir);
                app.open_folder(&app.info_state.data_dir);
            }
        });
    });
    ui.add_space(10.0);

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.columns(2, |cols| {
            theme::card(&mut cols[0], |ui| {
                ui.set_min_height(150.0);
                theme::card_title(ui, tr(lang, "Tempo de jogo & Sessões", "Playtime & Sessions"));
                theme::info_row(
                    ui,
                    tr(lang, "Total jogado", "Total playtime"),
                    &achievements::format_duration(total_playtime, lang),
                );
                theme::info_row(
                    ui,
                    if live_secs > 0 {
                        tr(lang, "Sessão atual", "Current session")
                    } else {
                        tr(lang, "Última sessão", "Last session")
                    },
                    &achievements::format_duration(session_shown, lang),
                );
                theme::info_row(
                    ui,
                    tr(lang, "Sessões iniciadas", "Total sessions"),
                    &app.info_state.stats.sessions.to_string(),
                );
                theme::info_row(
                    ui,
                    tr(lang, "Última vez jogado", "Last played"),
                    &saves::format_unix_time(app.info_state.stats.last_played_unix),
                );
                theme::info_row(ui, "Title ID", &app.info_state.title_id);
            });

            theme::card(&mut cols[1], |ui| {
                ui.set_min_height(150.0);
                theme::card_title(ui, tr(lang, "Progresso das Conquistas", "Achievement Progress"));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{unlocked_xbox} / {}", achievements::TOTAL_XBOX))
                            .font(theme::display(24.0))
                            .color(theme::TEXT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0}%", completion_frac * 100.0))
                                .size(15.0)
                                .strong()
                                .color(theme::accent()),
                        );
                    });
                });
                ui.add_space(6.0);
                theme::progress_bar(ui, completion_frac, 10.0);
                ui.add_space(10.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Catálogo oficial das 54 conquistas + 100% Platina rastreado offline direto do jogo em achievements.json (com suporte a achievements_catalog.json opcional).",
                        "Official catalog of all 54 achievements + 100% Platinum tracked offline from title hooks into achievements.json (optional achievements_catalog.json overrides supported).",
                    ))
                    .size(11.0)
                    .color(theme::MUTED),
                );
            });
        });

        ui.add_space(12.0);

        // Filter & search bar
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for filter in AchievementFilter::ALL {
                    let lbl = filter.label(lang);
                    let w = (lbl.chars().count() as f32 * 8.2 + 24.0).max(88.0);
                    if theme::segment(ui, lbl, app.info_filter == filter, w).clicked() {
                        app.info_filter = filter;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.info_search)
                            .desired_width(210.0)
                            .hint_text(tr(lang, "buscar nome, descrição ou #ID...", "search name, description or #ID...")),
                    );
                });
            });
        });

        ui.add_space(10.0);

        let query = app.info_search.trim().to_ascii_lowercase();
        let is_pt = lang.resolve() == crate::i18n::Language::PtBr;
        let mut shown = 0usize;

        for def in achievements::ALL {
            let is_platinum = def.xbox_id == 1000;
            let prog = app.info_state.progress.get(&def.xbox_id);
            let unlocked = prog.is_some_and(|p| p.unlocked);
            let percent = prog.map_or(0, |p| p.percent.min(100));
            let cur_steps = prog.map_or(0, |p| p.cur_steps);
            let target = prog
                .map_or(def.target_steps, |p| p.target_steps)
                .max(def.target_steps)
                .max(1);
            let in_progress = !unlocked && (cur_steps > 0 || percent > 0);

            // Hide meta-slot 0 when empty unless searching explicitly for 100%/platinum.
            if is_platinum && !unlocked && query.is_empty() && app.info_filter != AchievementFilter::All {
                continue;
            }

            let matches_filter = match app.info_filter {
                AchievementFilter::All => true,
                AchievementFilter::Unlocked => unlocked,
                AchievementFilter::InProgress => in_progress,
                AchievementFilter::Locked => !unlocked,
            };
            if !matches_filter {
                continue;
            }

            let custom = app.info_state.catalog.get(&def.xbox_id);
            let title = if let Some(c) = custom {
                c.name.clone()
            } else {
                def.title.to_owned()
            };
            let desc = if let Some(c) = custom
                && !c.description.trim().is_empty()
            {
                c.description.clone()
            } else if is_pt {
                def.desc_pt.to_owned()
            } else {
                def.desc_en.to_owned()
            };

            if !query.is_empty() {
                let id_s = format!("#{:02} {}", def.xbox_id, def.xbox_id);
                let hash_s = format!("{:08x}", def.joaat);
                if !title.to_ascii_lowercase().contains(&query)
                    && !desc.to_ascii_lowercase().contains(&query)
                    && !def.desc_en.to_ascii_lowercase().contains(&query)
                    && !def.desc_pt.to_ascii_lowercase().contains(&query)
                    && !id_s.contains(&query)
                    && !hash_s.contains(&query)
                {
                    continue;
                }
            }

            shown += 1;
            let border = if unlocked {
                if is_platinum {
                    theme::alpha(theme::GOLD, 120)
                } else {
                    theme::alpha(theme::MINT, 95)
                }
            } else {
                theme::BORDER_SOFT
            };

            egui::Frame::new()
                .fill(if unlocked { theme::CARD_TOP } else { theme::CARD })
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        // Trophy badge emblem
                        let (badge_rect, _) = ui.allocate_exact_size(vec2(38.0, 38.0), egui::Sense::hover());
                        let painter = ui.painter();
                        let bg_col = if unlocked {
                            if is_platinum {
                                Color32::from_rgb(0xb8, 0x86, 0x24)
                            } else {
                                Color32::from_rgb(0x10, 0x7c, 0x10)
                            }
                        } else {
                            theme::alpha(theme::BORDER, 140)
                        };
                        painter.circle_filled(badge_rect.center(), 17.5, bg_col);
                        let star_col = if unlocked { Color32::WHITE } else { theme::FAINT };
                        theme::star(painter, badge_rect.center(), if unlocked { 9.0 } else { 6.5 }, star_col);

                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&title).size(14.0).strong().color(if unlocked {
                                    theme::TEXT
                                } else {
                                    theme::MUTED
                                }));
                                theme::chip(
                                    ui,
                                    if is_platinum {
                                        "100%"
                                    } else if target > 1 {
                                        tr(lang, "Acumulativa", "Cumulative")
                                    } else {
                                        tr(lang, "Única", "Single")
                                    },
                                    if unlocked { theme::MINT } else { theme::LAVENDER },
                                );
                                if is_platinum {
                                    ui.label(
                                        RichText::new(tr(lang, "Platina", "Platinum"))
                                            .size(10.5)
                                            .color(theme::GOLD),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(format!("#{:02} · 0x{:08X}", def.xbox_id, def.joaat))
                                            .size(10.5)
                                            .color(theme::FAINT),
                                    );
                                }
                            });
                            ui.label(RichText::new(&desc).size(11.5).color(theme::MUTED));
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.vertical(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                    let status = if unlocked {
                                        prog.and_then(|p| p.unlocked_unix)
                                            .map(saves::format_unix_time)
                                            .unwrap_or_else(|| tr(lang, "Desbloqueada", "Unlocked").to_owned())
                                    } else if target > 1 {
                                        format!("{cur_steps} / {target} ({percent}%)")
                                    } else {
                                        tr(lang, "Bloqueada", "Locked").to_owned()
                                    };
                                    ui.label(RichText::new(status).size(11.5).color(if unlocked {
                                        theme::MINT
                                    } else if in_progress {
                                        theme::GOLD
                                    } else {
                                        theme::FAINT
                                    }));
                                });
                                if target > 1 || unlocked {
                                    let bar_w = 136.0;
                                    let (bar_rect, _) = ui.allocate_exact_size(vec2(bar_w, 6.0), egui::Sense::hover());
                                    let p = ui.painter();
                                    p.rect_filled(bar_rect, CornerRadius::same(3), theme::alpha(theme::BORDER, 160));
                                    let frac = if unlocked {
                                        1.0
                                    } else {
                                        (cur_steps as f32 / target as f32).max(percent as f32 / 100.0).clamp(0.0, 1.0)
                                    };
                                    if frac > 0.0 {
                                        let fill = egui::Rect::from_min_size(
                                            bar_rect.min,
                                            vec2((bar_rect.width() * frac).max(4.0), bar_rect.height()),
                                        );
                                        p.rect_filled(
                                            fill,
                                            CornerRadius::same(3),
                                            if unlocked { theme::MINT } else { theme::accent() },
                                        );
                                    }
                                }
                            });
                        });
                    });
                });
            ui.add_space(6.0);
        }

        if shown == 0 {
            theme::card(ui, |ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Nenhuma conquista encontrada com esse filtro.",
                        "No achievements match the current filter.",
                    ))
                    .size(13.0)
                    .color(theme::MUTED),
                );
            });
        }

        // Keep layout alignment clean relative to top center badge if needed
        let _ = pos2(0.0, 0.0);
    });
}
