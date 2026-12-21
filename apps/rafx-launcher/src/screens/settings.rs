//! Folders, cache, Discord, threads and the about card.

use eframe::egui::{self, RichText};

use crate::app::{RafxApp, human_size};
use crate::i18n::{self, tr};
use crate::theme;

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(lang, "Ajustes", "Settings"))
                    .font(theme::display(32.0))
                    .color(theme::TEXT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if i18n::language_switcher(ui, &mut app.settings, ["Português", "English"], 96.0) {
                    app.refresh_discord();
                }
                ui.label(
                    RichText::new(tr(lang, "Idioma", "Language"))
                        .size(12.0)
                        .color(theme::MUTED),
                );
            });
        });
        ui.add_space(10.0);

        let lang = app.settings.language;
        ui.columns(2, |cols| {
            theme::card(&mut cols[0], |ui| {
                ui.set_min_height(150.0);
                theme::card_title(ui, tr(lang, "Onde tudo fica", "Storage & Paths"));
                let base = crate::settings::base_dir();
                theme::info_row(ui, tr(lang, "Pasta do Rafx", "Rafx folder"), &base.display().to_string());
                theme::info_row(
                    ui,
                    tr(lang, "Cache de shaders", "Shader cache"),
                    &app.cache_bytes
                        .map(human_size)
                        .unwrap_or_else(|| tr(lang, "calculando...", "calculating...").to_owned()),
                );
                theme::info_row(
                    ui,
                    tr(lang, "Configurações do launcher", "Launcher config"),
                    "launcher.json",
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::pill(
                        ui,
                        tr(lang, "Abrir pasta do diagnóstico", "Open diagnostics folder"),
                        false,
                    )
                    .clicked()
                    {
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
                    if theme::pill(ui, tr(lang, "Restaurar jogo", "Reset game"), false).clicked() {
                        app.confirm_reset = true;
                    }
                });
            });

            theme::card(&mut cols[1], |ui| {
                ui.set_min_height(150.0);
                theme::card_title(ui, "Discord Rich Presence");
                let changed = theme::toggle(
                    ui,
                    tr(lang, "Mostrar o Rafx no Discord", "Show Rafx on Discord"),
                    &mut app.settings.discord,
                )
                .changed();
                if changed {
                    app.settings.save();
                    app.refresh_discord();
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Se a imagem não aparecer: envie assets\\discord\\kuromi_1024.png como asset \"kuromi\" no portal do Discord.",
                        "If the image does not show: upload assets\\discord\\kuromi_1024.png as asset \"kuromi\" in the Discord portal.",
                    ))
                    .size(10.0)
                    .color(theme::FAINT),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(crate::settings::REPO_URL).size(10.5).color(theme::LAVENDER));
            });
        });

        ui.add_space(12.0);

        ui.columns(2, |cols| {
            theme::card(&mut cols[0], |ui| {
                ui.set_min_height(130.0);
                theme::card_title(ui, tr(lang, "Contador de FPS", "FPS Counter"));
                let settings = &mut app.settings;
                let mut changed = theme::toggle(
                    ui,
                    tr(lang, "Mostrar ao abrir o jogo", "Show on launch"),
                    &mut settings.perf_visible,
                )
                .changed();
                ui.horizontal_wrapped(|ui| {
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut settings.perf_scale, 75..=175)
                                .suffix("%")
                                .text(tr(lang, "Tamanho", "Size")),
                        )
                        .changed();
                    egui::ComboBox::from_id_salt("perf_corner")
                        .selected_text(settings.perf_corner.label(lang))
                        .show_ui(ui, |ui| {
                            for corner in crate::settings::PerfCorner::ALL {
                                changed |= ui
                                    .selectable_value(&mut settings.perf_corner, corner, corner.label(lang))
                                    .changed();
                            }
                        });
                });
                theme::info_row(
                    ui,
                    "F9",
                    tr(
                        lang,
                        "FPS → diagnóstico → oculto. Os ajustes valem ao abrir o jogo.",
                        "FPS → diagnostics → hidden. Applies on launch.",
                    ),
                );
                if changed {
                    settings.save();
                }
            });

            theme::card(&mut cols[1], |ui| {
                ui.set_min_height(130.0);
                theme::card_title(ui, tr(lang, "Conteúdo adicional", "Additional Content"));
                if theme::toggle(
                    ui,
                    tr(lang, "Ativar Ultimate Edition", "Enable Ultimate Edition"),
                    &mut app.settings.ultimate_edition,
                )
                .changed()
                {
                    app.settings.save();
                }
                if theme::toggle(
                    ui,
                    tr(lang, "Ativar Vice City Pack", "Enable Vice City Pack"),
                    &mut app.settings.vice_city_pack,
                )
                .changed()
                {
                    app.settings.save();
                }
                ui.add_space(4.0);
                theme::info_row(ui, "Ultimate Edition", "9PN4LLBR8RCH");
                theme::info_row(ui, "Vice City Pack", "9PLVSSH8849X");
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Concede licenças offline no XStore via RAFX_OWNED.",
                        "Grants offline XStore durable entitlements via RAFX_OWNED.",
                    ))
                    .size(10.0)
                    .color(theme::FAINT),
                );
            });
        });

        ui.add_space(12.0);

        ui.columns(2, |cols| {
            theme::card(&mut cols[0], |ui| {
                ui.set_min_height(150.0);
                theme::card_title(ui, tr(lang, "Desempenho", "Performance"));
                let mut changed = false;
                theme::section(
                    ui,
                    tr(lang, "Threads da compilação de shaders", "Shader compilation threads"),
                );
                ui.horizontal_wrapped(|ui| {
                    let width = (ui.available_width() - 32.0) / 5.0;
                    for choice in [
                        crate::settings::CompileThreads::Auto,
                        crate::settings::CompileThreads::Low,
                        crate::settings::CompileThreads::Medium,
                        crate::settings::CompileThreads::High,
                        crate::settings::CompileThreads::Max,
                    ] {
                        if theme::segment(ui, choice.label(lang), app.settings.compile_threads == choice, width)
                            .clicked()
                        {
                            app.settings.compile_threads = choice;
                            changed = true;
                        }
                    }
                });
                ui.add_space(8.0);
                theme::section(ui, tr(lang, "Threads de gravação do jogo", "Game recording threads"));
                ui.horizontal_wrapped(|ui| {
                    let width = (ui.available_width() - 32.0) / 5.0;
                    for choice in [
                        crate::settings::RecordThreads::Auto,
                        crate::settings::RecordThreads::Five,
                        crate::settings::RecordThreads::Six,
                        crate::settings::RecordThreads::Seven,
                        crate::settings::RecordThreads::Eight,
                    ] {
                        if theme::segment(ui, choice.label(lang), app.settings.record_threads == choice, width)
                            .clicked()
                        {
                            app.settings.record_threads = choice;
                            changed = true;
                        }
                    }
                });
                if changed {
                    app.settings.save();
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Menos threads ajudam em processadores de 4 a 8 núcleos; Automático deixa o Rafx decidir.",
                        "Fewer threads help 4 to 8 core CPUs; Auto lets Rafx decide.",
                    ))
                    .size(10.0)
                    .color(theme::FAINT),
                );
            });

            theme::card(&mut cols[1], |ui| {
                ui.set_min_height(150.0);
                theme::card_title(ui, tr(lang, "Dentro do jogo", "In-game controls"));
                theme::info_row(
                    ui,
                    "F9",
                    tr(
                        lang,
                        "liga e desliga o painel de performance",
                        "toggles performance overlay",
                    ),
                );
                theme::info_row(
                    ui,
                    "F10",
                    tr(lang, "abre o menu de configurações", "opens settings menu"),
                );
                theme::info_row(
                    ui,
                    "F10 > HUD",
                    tr(
                        lang,
                        "tamanho do painel e das infos",
                        "overlay size and details",
                    ),
                );
                theme::info_row(ui, "F7", tr(lang, "primeira pessoa", "first person"));
                theme::info_row(ui, "Backspace", tr(lang, "menu do MFG Unlocker", "MFG Unlocker menu"));
            });
        });

        ui.add_space(12.0);

        theme::card(ui, |ui| {
            ui.set_min_height(104.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                theme::paint_image(ui, rect, app.kuromi.texture(false));
                ui.vertical(|ui| {
                    ui.label(RichText::new("Rafx").font(theme::display(24.0)).color(theme::TEXT));
                    ui.label(RichText::new("0.1.0 · Windows").size(10.5).color(theme::MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Kuromi é uma personagem da Sanrio.",
                            "Kuromi is a character by Sanrio.",
                        ))
                        .size(10.0)
                        .color(theme::FAINT),
                    );
                });
            });
            ui.add_space(6.0);
            ui.label(RichText::new("GPL-3.0-or-later").size(11.0).color(theme::FAINT));
            ui.label(RichText::new(crate::settings::REPO_URL).size(10.5).color(theme::LAVENDER));
        });
    });
}
