//! Saves manager: current save status, auto-discovery from other ports,
//! preview & import, automatic backups, and 1-click restore.

use eframe::egui::{self, RichText};

use crate::app::RafxApp;
use crate::i18n::{tf, tr};
use crate::{saves, theme};

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(lang, "Saves", "Saves"))
                    .font(theme::display(32.0))
                    .color(theme::TEXT),
            );
            theme::chip(
                ui,
                &format!("Title {}", app.saves_state.title_id),
                theme::LAVENDER,
            );
            if app.saves_scanning {
                theme::chip(
                    ui,
                    tr(lang, "Verificando...", "Checking..."),
                    theme::GOLD,
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::pill_state(
                    ui,
                    tr(lang, "Atualizar", "Refresh"),
                    false,
                    None,
                    !app.saves_scanning,
                )
                .clicked()
                {
                    app.refresh_saves();
                }
                if theme::pill(ui, tr(lang, "Abrir pasta", "Open folder"), false).clicked() {
                    let _ = std::fs::create_dir_all(&app.saves_state.saves_dir);
                    app.open_folder(&app.saves_state.saves_dir);
                }
            });
        });
        ui.add_space(10.0);

        // Card 1: Active saves status & manual backup trigger
        theme::card(ui, |ui| {
            theme::card_title(ui, tr(lang, "Saves ativos no Rafx", "Active Rafx saves"));
            let slots_label = if app.saves_state.story_slots == 1 {
                tr(lang, "1 slot", "1 slot").to_owned()
            } else {
                tf(lang, "{0} slots", &[&app.saves_state.story_slots.to_string()])
            };
            let slots_text = format!("{slots_label} ({} cont.)", app.saves_state.total_containers);
            theme::info_row(
                ui,
                tr(lang, "Pasta", "Folder"),
                &app.saves_state.saves_dir.display().to_string(),
            );
            theme::info_row(
                ui,
                tr(lang, "Slots de história", "Story save slots"),
                &slots_text,
            );
            theme::info_row(
                ui,
                tr(lang, "Última modificação", "Last updated"),
                &app.saves_state
                    .newest_unix
                    .map(saves::format_unix_time)
                    .unwrap_or_else(|| "-".to_owned()),
            );
            if !app.saves_state.slot_labels.is_empty() {
                theme::info_row(
                    ui,
                    tr(lang, "Capítulos", "Chapters"),
                    &app.saves_state.slot_labels.join(" • "),
                );
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if theme::pill_state(
                    ui,
                    tr(lang, "Criar backup manual", "Create backup"),
                    false,
                    None,
                    app.saves_state.story_slots > 0 && app.runner.is_none(),
                )
                .clicked()
                {
                    let tid = app.saves_state.title_id.clone();
                    match saves::create_manual_backup(&crate::settings::base_dir(), &tid) {
                        Ok(b) => {
                            app.notify(
                                format!("Backup criado: {}", b.dir_name),
                                false,
                            );
                            app.refresh_saves();
                        }
                        Err(e) => app.notify(e, true),
                    }
                }
            });
        });

        ui.add_space(12.0);

        // Card 2: Import saves from another port or folder
        theme::card(ui, |ui| {
            theme::card_title(
                ui,
                tr(
                    lang,
                    "Importar save de outro port ou pasta",
                    "Import saves from another port or folder",
                ),
            );
            ui.label(
                RichText::new(tr(
                    lang,
                    "Os saves atuais são salvos automaticamente em backup antes de qualquer importação.",
                    "Your current saves are automatically backed up before any import.",
                ))
                .size(12.0)
                .color(theme::MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if theme::pill_state(
                    ui,
                    tr(lang, "Escolher pasta de save...", "Choose save folder..."),
                    true,
                    None,
                    app.runner.is_none(),
                )
                .clicked()
                {
                    if let Some(folder) = rfd::FileDialog::new()
                        .set_title(tr(
                            lang,
                            "Escolha a pasta data, 7952987A ou saves",
                            "Select data, 7952987A or saves folder",
                        ))
                        .pick_folder()
                    {
                        let tid = app.saves_state.title_id.clone();
                        match saves::resolve_saves_dir(&folder, &tid).and_then(|saves_dir| {
                            let label = folder
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("Custom")
                                .to_owned();
                            saves::preview_import(
                                &saves_dir,
                                &label,
                                &crate::settings::base_dir(),
                                &tid,
                            )
                        }) {
                            Ok(preview) => app.save_preview = Some(preview),
                            Err(e) => app.notify(e, true),
                        }
                    }
                }
                theme::toggle(
                    ui,
                    tr(
                        lang,
                        "Manter slots atuais ausentes na origem",
                        "Keep current slots absent from source",
                    ),
                    &mut app.keep_other_slots,
                );
            });

            if !app.discovered_saves.is_empty() {
                ui.add_space(10.0);
                theme::section(
                    ui,
                    tr(lang, "Ports detectados neste PC", "Detected ports on this PC"),
                );
                let discovered = app.discovered_saves.clone();
                for src in discovered {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&src.label)
                                    .size(13.0)
                                    .color(theme::TEXT)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} • {} slot(s) ({} cont.) • {}",
                                    src.display_path.display(),
                                    src.story_slots,
                                    src.total_containers,
                                    src.newest_unix
                                        .map(saves::format_unix_time)
                                        .unwrap_or_else(|| "-".to_owned()),
                                ))
                                .size(11.0)
                                .color(theme::FAINT),
                            );
                            if !src.slot_labels.is_empty() {
                                ui.label(
                                    RichText::new(src.slot_labels.join(" • "))
                                        .size(10.5)
                                        .color(theme::MUTED),
                                );
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::pill_state(
                                ui,
                                tr(lang, "Visualizar", "Preview"),
                                false,
                                None,
                                app.runner.is_none(),
                            )
                            .clicked()
                            {
                                let tid = app.saves_state.title_id.clone();
                                match saves::preview_import(
                                    &src.saves_dir,
                                    &src.label,
                                    &crate::settings::base_dir(),
                                    &tid,
                                ) {
                                    Ok(preview) => app.save_preview = Some(preview),
                                    Err(e) => app.notify(e, true),
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            }

            if let Some(preview) = app.save_preview.clone() {
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(theme::CARD_TOP)
                    .stroke(egui::Stroke::new(1.0, theme::PINK_DEEP))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        theme::card_title(
                            ui,
                            &format!(
                                "{}: {}",
                                tr(lang, "Confirmar importação", "Confirm import"),
                                preview.source_label
                            ),
                        );
                        theme::info_row(
                            ui,
                            tr(lang, "Slots de história encontrados", "Incoming story slots"),
                            &format!("{} ({} cont.)", preview.incoming_slots, preview.incoming_containers),
                        );
                        theme::info_row(
                            ui,
                            tr(lang, "Data do save de origem", "Incoming save date"),
                            &preview
                                .incoming_newest
                                .map(saves::format_unix_time)
                                .unwrap_or_else(|| "-".to_owned()),
                        );
                        if preview.older_than_current
                            && let Some(cur_t) = preview.current_newest
                        {
                            theme::info_row(
                                ui,
                                tr(lang, "Data do save atual", "Current save date"),
                                &saves::format_unix_time(cur_t),
                            );
                        }
                        if !preview.slot_labels.is_empty() {
                            theme::info_row(
                                ui,
                                tr(lang, "Capítulos", "Chapters"),
                                &preview.slot_labels.join(" • "),
                            );
                        }
                        if !preview.replaced_slots.is_empty() {
                            theme::info_row(
                                ui,
                                tr(lang, "Slots que serão substituídos", "Replaced slots"),
                                &preview.replaced_slots.join(", "),
                            );
                        }
                        if app.keep_other_slots && preview.preserved_slots > 0 {
                            theme::info_row(
                                ui,
                                tr(lang, "Slots locais mantidos", "Local slots kept"),
                                &preview.preserved_slots.to_string(),
                            );
                        }
                        if preview.older_than_current {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Atenção: este save é mais antigo que o seu save atual.",
                                    "Warning: this save is older than your active save.",
                                ))
                                .size(12.0)
                                .color(theme::GOLD),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if theme::pill(
                                ui,
                                tr(lang, "Confirmar e importar", "Confirm import"),
                                true,
                            )
                            .clicked()
                            {
                                let tid = app.saves_state.title_id.clone();
                                let keep = app.keep_other_slots;
                                match saves::import_saves(
                                    &preview.saves_dir,
                                    &preview.source_label,
                                    &crate::settings::base_dir(),
                                    &tid,
                                    keep,
                                ) {
                                    Ok(done) => {
                                        app.save_preview = None;
                                        app.notify(
                                            format!(
                                                "{} ({} slots)",
                                                tr(lang, "Saves importados!", "Saves imported!"),
                                                done.slots
                                            ),
                                            false,
                                        );
                                        app.refresh_saves();
                                    }
                                    Err(e) => app.notify(e, true),
                                }
                            }
                            if theme::pill(ui, tr(lang, "Cancelar", "Cancel"), false).clicked() {
                                app.save_preview = None;
                            }
                        });
                    });
            }
        });

        ui.add_space(12.0);

        // Card 3: Backups & 1-click restore
        theme::card(ui, |ui| {
            theme::card_title(
                ui,
                tr(lang, "Backups automáticos", "Automatic backups"),
            );
            if app.saves_state.backups.is_empty() {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Nenhum backup ainda. Um backup é criado automaticamente antes de importar ou restaurar.",
                        "No backups yet. A backup is created automatically before importing or restoring.",
                    ))
                    .size(12.0)
                    .color(theme::FAINT),
                );
            } else {
                let backups = app.saves_state.backups.clone();
                let tid = app.saves_state.title_id.clone();
                for backup in backups {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&backup.reason)
                                    .size(13.0)
                                    .color(theme::TEXT)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} • {} slots • {}",
                                    backup.dir_name,
                                    backup.story_slots,
                                    saves::format_unix_time(backup.created_unix),
                                ))
                                .size(11.0)
                                .color(theme::FAINT),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::pill_state(
                                ui,
                                tr(lang, "Apagar", "Delete"),
                                false,
                                None,
                                app.runner.is_none(),
                            )
                            .clicked()
                            {
                                if let Err(e) = saves::delete_backup(
                                    &backup.dir_name,
                                    &crate::settings::base_dir(),
                                    &tid,
                                ) {
                                    app.notify(e, true);
                                } else {
                                    app.refresh_saves();
                                }
                            }
                            if theme::pill_state(
                                ui,
                                tr(lang, "Restaurar", "Restore"),
                                false,
                                None,
                                app.runner.is_none(),
                            )
                            .clicked()
                            {
                                match saves::restore_backup(
                                    &backup.dir_name,
                                    &crate::settings::base_dir(),
                                    &tid,
                                ) {
                                    Ok(out) => {
                                        app.notify(
                                            format!(
                                                "{} ({} slots)",
                                                tr(lang, "Backup restaurado!", "Backup restored!"),
                                                out.slots
                                            ),
                                            false,
                                        );
                                        app.refresh_saves();
                                    }
                                    Err(e) => app.notify(e, true),
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            }
        });
    });
}
