//! The first screen: welcome, the game, the console and input choice, this
//! PC and the NVIDIA shader heap.

use eframe::egui::{self, Align2, Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, pos2, vec2};

use crate::app::{GameState, RafxApp};
use crate::i18n::{tf, tr};
use crate::settings::{Console, InputKind};
use crate::theme::{self, body};

pub fn show(app: &mut RafxApp, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        hero(app, ui);
        ui.add_space(12.0);
        ui.columns(2, |cols| {
            game_card(app, &mut cols[0]);
            quick_card(app, &mut cols[1]);
        });
        ui.add_space(12.0);
        ui.columns(2, |cols| {
            pc_card(app, &mut cols[0]);
            gpu_card(app, &mut cols[1]);
        });
        ui.add_space(12.0);
        start_card(app, ui);
    });
}

fn seg_row<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    label: &str,
    options: &[(T, &str)],
    value: &mut T,
) -> bool {
    theme::section(ui, label);
    let mut changed = false;
    for chunk in options.chunks(3) {
        ui.horizontal(|ui| {
            let gaps = ui.spacing().item_spacing.x * (chunk.len().saturating_sub(1)) as f32;
            let width = ((ui.available_width() - gaps) / chunk.len() as f32).max(40.0);
            for &(option, text) in chunk {
                if theme::segment(ui, text, *value == option, width).clicked() {
                    *value = option;
                    changed = true;
                }
            }
        });
    }
    ui.add_space(6.0);
    changed
}

/// The start options: the same ones the package's `options.ini` and
/// `series-*.cmd` scripts take.
fn start_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    use crate::settings::{FpsCap, Resolution, Upscaler, UpscalerScale};

    let lang = app.settings.language;
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            theme::card_title(ui, tr(lang, "Iniciar", "Launch"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let series_s_label = if app.system.vram_mb() > 0 && app.system.vram_mb() <= crate::settings::LOW_VRAM_THRESHOLD_MB {
                    "Series S + Stream 1800"
                } else {
                    "Series S + Stream 2500"
                };
                if theme::pill(ui, series_s_label, false).clicked() {
                    app.settings.console = Console::SeriesS;
                    app.settings.start.series_s();
                    app.settings.start.stream_budget = crate::settings::recommended_stream_budget(
                        Console::SeriesS,
                        app.system.vram_mb(),
                    );
                    app.settings.save();
                    app.sync_start_to_ini();
                }
                if theme::pill(ui, tr(lang, "Series X padrão", "Series X default"), false).clicked() {
                    app.settings.console = Console::SeriesX;
                    app.settings.start.series_x();
                    let rec = crate::settings::recommended_stream_budget(Console::SeriesX, app.system.vram_mb());
                    if rec > 0 {
                        app.settings.start.stream_budget = rec;
                    }
                    app.settings.save();
                    app.sync_start_to_ini();
                }
            });
        });
        let budget = if app.settings.start.stream_budget == 0 {
            tr(lang, "stream padrão", "default stream").to_owned()
        } else {
            format!("stream {}", app.settings.start.stream_budget)
        };
        ui.label(
            RichText::new(format!(
                "{} fps · {} · {} · {} · {}",
                app.settings.start.fps.label(lang),
                app.settings.start.resolution.label(lang),
                app.settings.start.upscaler.label(lang),
                app.settings.start.scale.label(lang),
                budget
            ))
            .size(10.0)
            .color(theme::FAINT),
        );
        ui.add_space(8.0);
        let mut changed = false;
        let default_label = tr(lang, "Padrão", "Default");
        ui.columns(2, |cols| {
            changed |= seg_row(
                &mut cols[0],
                "FPS",
                &[
                    (FpsCap::Title, default_label),
                    (FpsCap::Fps30, "30"),
                    (FpsCap::Fps40, "40"),
                    (FpsCap::Fps60, "60"),
                    (FpsCap::Fps120, "120"),
                    (FpsCap::Uncapped, tr(lang, "Sem limite", "Uncapped")),
                ],
                &mut app.settings.start.fps,
            );
            cols[0].horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Outros FPS:", "Other FPS:")).size(11.0).color(theme::MUTED));
                let picked_extra = match app.settings.start.fps {
                    FpsCap::Fps75 | FpsCap::Fps90 | FpsCap::Fps144 | FpsCap::Fps240 => {
                        app.settings.start.fps.label(lang)
                    }
                    _ => "-",
                };
                egui::ComboBox::from_id_salt("home_fps_extra")
                    .selected_text(picked_extra)
                    .width(96.0)
                    .show_ui(ui, |ui| {
                        for fps in [FpsCap::Fps75, FpsCap::Fps90, FpsCap::Fps144, FpsCap::Fps240] {
                            changed |= ui
                                .selectable_value(&mut app.settings.start.fps, fps, fps.label(lang))
                                .changed();
                        }
                    });
            });
            cols[0].add_space(6.0);
            changed |= seg_row(
                &mut cols[0],
                tr(lang, "Resolução", "Resolution"),
                &[
                    (Resolution::Title, default_label),
                    (Resolution::P720, "720p"),
                    (Resolution::P936, "936p"),
                    (Resolution::P1080, "1080p"),
                    (Resolution::P1440, "1440p"),
                    (Resolution::Uhd4k, "4K"),
                ],
                &mut app.settings.start.resolution,
            );
            cols[0].horizontal(|ui| {
                ui.label(RichText::new("16:10 (Any-Res):").size(11.0).color(theme::MUTED));
                let picked_16_10 = if app.settings.start.resolution.is_16_10() {
                    app.settings.start.resolution.label(lang)
                } else {
                    "-"
                };
                egui::ComboBox::from_id_salt("home_res_16_10")
                    .selected_text(picked_16_10)
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for res in Resolution::WIDESCREEN_16_10 {
                            changed |= ui
                                .selectable_value(&mut app.settings.start.resolution, res, res.label(lang))
                                .changed();
                        }
                    });
            });
            cols[0].add_space(6.0);
            changed |= seg_row(
                &mut cols[0],
                "Upscaler",
                &[
                    (Upscaler::Title, default_label),
                    (Upscaler::Off, tr(lang, "Desligado", "Off")),
                    (Upscaler::Dlss, "DLSS"),
                    (Upscaler::Fsr, "FSR"),
                    (Upscaler::Xess, "XeSS"),
                ],
                &mut app.settings.start.upscaler,
            );
            changed |= seg_row(
                &mut cols[1],
                tr(lang, "Escala do upscaler", "Upscaler scale"),
                &[
                    (UpscalerScale::Auto, "Auto"),
                    (UpscalerScale::Native, tr(lang, "Nativo", "Native")),
                    (UpscalerScale::UltraQuality, tr(lang, "Ultra qualidade", "Ultra quality")),
                    (UpscalerScale::Quality, tr(lang, "Qualidade", "Quality")),
                    (UpscalerScale::Balanced, tr(lang, "Equilibrado", "Balanced")),
                    (UpscalerScale::Performance, tr(lang, "Desempenho", "Performance")),
                    (UpscalerScale::Ultra, "Ultra"),
                ],
                &mut app.settings.start.scale,
            );
            let budgets: Vec<(u32, &str)> = crate::settings::STREAM_BUDGETS
                .iter()
                .copied()
                .zip([default_label, "1500", "1800", "2000", "2250", "2500", "3000"])
                .collect();
            changed |= seg_row(&mut cols[1], "Stream budget (MB)", &budgets, &mut app.settings.start.stream_budget);
            cols[1].label(
                RichText::new(tr(
                    lang,
                    "Menos MB = menos VRAM; 1800–2250 para 8 GB, 2500 para 10–12 GB.",
                    "Lower MB = less VRAM; 1800–2250 for 8 GB, 2500 for 10–12 GB.",
                ))
                .size(10.0)
                .color(theme::FAINT),
            );
            if let Some(rec) = crate::settings::vram_budget_warning(
                app.settings.console,
                app.system.vram_mb(),
                app.settings.start.stream_budget,
            ) {
                cols[1].horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "GPU ~8 GB: Padrão/3000 MB podem exceder ~6,4 GiB de VRAM.",
                            "~8 GB GPU: Default/3000 MB can exceed the ~6.4 GiB VRAM budget.",
                        ))
                        .size(10.0)
                        .color(theme::GOLD),
                    );
                    let rec_s = rec.to_string();
                    let btn = tf(lang, "Use {0} MB", &[&rec_s]);
                    if ui.small_button(btn).clicked() {
                        app.settings.start.stream_budget = rec;
                        changed = true;
                    }
                });
            }
        });
        if changed {
            app.settings.save();
            app.sync_start_to_ini();
            if app.settings.start.upscaler == Upscaler::Xess
                && !crate::deps::xess_present(app.settings.xess_dir.as_deref())
                && app.dep_rx.is_none()
            {
                app.download_xess();
                app.notify(
                    tr(
                        lang,
                        "Baixando Intel XeSS v3.0.2 automaticamente...",
                        "Downloading Intel XeSS v3.0.2 automatically...",
                    ),
                    false,
                );
            }
        }
    });
}

fn hero(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    let height = 152.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter().clone();
    let steps = 48;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let color = theme::mix(theme::CARD_TOP, theme::PURPLE_DEEP, t * 0.75);
        let x0 = rect.left() + rect.width() * i as f32 / steps as f32;
        let x1 = rect.left() + rect.width() * (i + 1) as f32 / steps as f32;
        painter.rect_filled(
            egui::Rect::from_min_max(pos2(x0, rect.top()), pos2(x1 + 0.5, rect.bottom())),
            0.0,
            color,
        );
    }
    painter.rect_stroke(rect, theme::RADIUS, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);

    let kuromi = app.kuromi.texture(false);
    let size = kuromi.resolution_vec2();
    let scale = (height - 18.0) / size.y;
    let image = egui::Rect::from_center_size(pos2(rect.right() - 84.0, rect.center().y + 8.0), size * scale);
    painter.image(
        kuromi.id(),
        image,
        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );

    let left = rect.left() + 22.0;
    painter.text(
        pos2(left, rect.top() + 34.0),
        Align2::LEFT_TOP,
        tr(lang, "Bem-vindo ao Rafx", "Welcome to Rafx"),
        theme::display(30.0),
        theme::TEXT,
    );
    let status = match &app.game {
        GameState::Found(_) => (tr(lang, "Jogo detectado", "Game detected"), theme::MINT),
        GameState::Searching => (tr(lang, "Procurando o jogo...", "Searching for game..."), theme::GOLD),
        GameState::None => (tr(lang, "Jogo não encontrado", "Game not found"), theme::ROSE),
    };
    let font = body(11.5);
    let galley = painter.layout_no_wrap(status.0.to_owned(), font, status.1);
    let chip = egui::Rect::from_min_size(
        pos2(left, rect.top() + 104.0),
        galley.size() + vec2(20.0, 8.0),
    );
    painter.rect_filled(chip, CornerRadius::same(9), theme::alpha(status.1, 26));
    painter.rect_stroke(chip, CornerRadius::same(9), Stroke::new(1.0, theme::alpha(status.1, 90)), StrokeKind::Inside);
    painter.galley(chip.min + vec2(10.0, 4.0), galley, status.1);

    if let Some(rel) = &app.available_update {
        let upd_text = format!("v{} {} ->", rel.version, tr(lang, "disponível", "available"));
        let u_galley = painter.layout_no_wrap(upd_text, body(11.5), theme::GOLD);
        let u_rect = egui::Rect::from_min_size(
            pos2(chip.right() + 10.0, chip.top()),
            u_galley.size() + vec2(20.0, 8.0),
        );
        let u_resp = ui.interact(u_rect, ui.scope_id().with("hero_upd_btn"), Sense::click());
        let bg_alpha = if u_resp.hovered() { 48 } else { 28 };
        painter.rect_filled(u_rect, CornerRadius::same(9), theme::alpha(theme::GOLD, bg_alpha));
        painter.rect_stroke(u_rect, CornerRadius::same(9), Stroke::new(1.0, theme::alpha(theme::GOLD, 110)), StrokeKind::Inside);
        painter.galley(u_rect.min + vec2(10.0, 4.0), u_galley, theme::GOLD);
        if u_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if u_resp.clicked() {
            app.screen = crate::app::Screen::Settings;
            app.settings_tab = crate::screens::settings::SettingsTab::Launcher;
        }
    }
}

fn game_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        theme::card_title(ui, tr(lang, "Jogo", "Game"));
        match &app.game {
            GameState::Found(path) => {
                theme::status_dot(
                    ui,
                    theme::MINT,
                    tr(
                        lang,
                        "game_scarlett_master.exe detectado",
                        "game_scarlett_master.exe detected",
                    ),
                );
                let full = path.display().to_string();
                let short = truncate_middle(&full, 46);
                ui.label(RichText::new(short).monospace().size(11.0).color(theme::MUTED))
                    .on_hover_text(full);
            }
            GameState::Searching => {
                theme::status_dot(ui, theme::GOLD, tr(lang, "Procurando nas unidades...", "Searching drives..."));
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Aguarde, a busca roda em segundo plano.",
                        "Please wait, scanning in the background.",
                    ))
                    .size(11.0)
                    .color(theme::FAINT),
                );
            }
            GameState::None => {
                theme::status_dot(ui, theme::ROSE, tr(lang, "Não encontrado", "Not found"));
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Aponte a pasta do jogo para liberar o Rafx.",
                        "Select the game folder to enable Rafx.",
                    ))
                    .size(11.0)
                    .color(theme::FAINT),
                );
            }
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if theme::pill(ui, tr(lang, "Detectar", "Detect"), false).clicked() {
                app.start_search();
            }
            if theme::pill(ui, tr(lang, "Procurar...", "Browse..."), false).clicked() {
                app.pick_game();
            }
            if let Some(path) = app.game_path().cloned() {
                if theme::pill(ui, tr(lang, "Abrir pasta", "Open folder"), false).clicked() {
                    app.open_folder(&crate::settings::game_dir(&path));
                }
            }
        });
    });
}

fn quick_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        theme::card_title(ui, tr(lang, "Como você joga", "How you play"));
        theme::section(ui, "Console");
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).max(60.0);
            if theme::segment(ui, "Series S", app.settings.console == Console::SeriesS, width).clicked() {
                app.settings.console = Console::SeriesS;
                app.settings.save();
            }
            if theme::segment(ui, "Series X", app.settings.console == Console::SeriesX, width).clicked() {
                app.settings.console = Console::SeriesX;
                app.settings.save();
            }
        });
        ui.add_space(8.0);
        theme::section(ui, tr(lang, "Entrada", "Input"));
        ui.horizontal(|ui| {
            let gaps = ui.spacing().item_spacing.x * 3.0;
            let width = ((ui.available_width() - gaps) / 4.0).max(52.0);
            for (kind, label) in [
                (InputKind::Auto, "Auto"),
                (InputKind::Controller, tr(lang, "Controle", "Xbox")),
                (InputKind::Keyboard, tr(lang, "Teclado", "M&K")),
                (InputKind::PlayStation, "PS5"),
            ] {
                if theme::segment(ui, label, app.settings.input == kind, width).clicked() {
                    app.settings.input = kind;
                    app.settings.save();
                    app.sync_start_to_ini();
                }
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new(app.settings.input.hint(lang)).size(11.0).color(theme::FAINT));
        let vram = app.system.vram_mb();
        if vram >= 1024 {
            let gb = vram as f64 / 1024.0;
            let gb_s = format!("{gb:.0}");
            let msg = if vram <= 10 * 1024 {
                tr(
                    lang,
                    "{gb} GB de VRAM: Series X libera Native/DLAA com streaming automático (use Series S só para economizar VRAM).",
                    "{gb} GB VRAM detected: Series X unlocks Native/DLAA with auto streaming (use Series S only to save VRAM).",
                )
            } else {
                tr(
                    lang,
                    "{gb} GB de VRAM: perfil Series X recomendado (Native/DLAA liberado).",
                    "{gb} GB VRAM detected: full Series X profile recommended (Native/DLAA unlocked).",
                )
            };
            ui.label(
                RichText::new(msg.replace("{gb}", &gb_s))
                    .size(10.0)
                    .color(theme::FAINT),
            );
        }
    });
}

fn pc_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        theme::card_title(ui, tr(lang, "Seu PC", "Your PC"));
        let cpu = if app.system.cpu.is_empty() {
            tr(lang, "Processador desconhecido", "Unknown processor")
        } else {
            &app.system.cpu
        };
        theme::info_row(ui, tr(lang, "Processador", "Processor"), cpu);
        theme::info_row(
            ui,
            tr(lang, "Núcleos", "Cores"),
            &format!("{} threads", app.system.threads),
        );
        theme::info_row(
            ui,
            tr(lang, "Memória RAM", "RAM"),
            &format!("{:.1} GB", app.system.ram_mb as f64 / 1024.0),
        );
        let gpu = app
            .system
            .gpu()
            .map(|g| g.name.clone())
            .unwrap_or_else(|| tr(lang, "não detectada", "not detected").to_owned());
        theme::info_row(ui, tr(lang, "Placa de vídeo", "GPU"), &gpu);
        theme::info_row(ui, "VRAM", &format!("{:.1} GB", app.system.vram_mb() as f64 / 1024.0));
        theme::info_row(ui, tr(lang, "Sistema", "OS"), &app.system.os);
    });
}

fn gpu_card(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    theme::card(ui, |ui| {
        ui.set_min_height(150.0);
        ui.horizontal(|ui| {
            theme::card_title(ui, tr(lang, "Placa de vídeo", "Graphics Card"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let vendor = app.system.vendor().label(lang);
                theme::chip(
                    ui,
                    &tf(lang, "{0} detected", &[vendor]),
                    theme::MINT,
                );
            });
        });
        ui.add_space(8.0);
        nvidia_body(app, ui);
    });
}

fn nvidia_body(app: &mut RafxApp, ui: &mut egui::Ui) {
    let lang = app.settings.language;
    ui.label(
        RichText::new(tr(
            lang,
            "Shader heap do driver: evita o Device Lost (0x887A0005).",
            "Driver shader heap: prevents Device Lost (0x887A0005).",
        ))
        .size(11.0)
        .color(theme::FAINT),
    );
    let current = match app.heap_actual {
        Some(mb) => format!("{mb} MB"),
        None if app.heap_rx.is_some() => tr(lang, "verificando...", "checking...").to_owned(),
        None => tr(lang, "indisponível", "unavailable").to_owned(),
    };
    theme::info_row(ui, tr(lang, "Heap atual do driver", "Current driver heap"), &current);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if theme::pill(ui, "1024 MB", false).clicked() {
            app.nv_profile(1024);
        }
        if theme::pill(ui, "2048 MB", false).clicked() {
            app.nv_profile(2048);
        }
    });
    ui.add_space(4.0);
    let recommended = if app.system.vram_mb() > 0 && app.system.vram_mb() <= 10 * 1024 { 1024 } else { 2048 };
    let rec_mb = recommended.to_string();
    ui.label(
        RichText::new(tf(lang, "Recommended for your VRAM: {0} MB.", &[&rec_mb]))
        .size(10.5)
        .color(theme::FAINT),
    );
    ui.label(
        RichText::new(tr(
            lang,
            "Pede permissão de administrador.",
            "Requires administrator permission.",
        ))
        .size(10.5)
        .color(theme::FAINT),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        theme::status_dot(
            ui,
            if crate::deps::fsr_present() { theme::MINT } else { theme::GOLD },
            if crate::deps::fsr_present() {
                tr(lang, "FSR instalado", "FSR installed")
            } else {
                tr(lang, "FSR não instalado", "FSR not installed")
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.dep_rx.is_none() && theme::pill(ui, tr(lang, "Baixar FSR", "Download FSR"), false).clicked() {
                app.download_fsr();
            }
        });
    });
    ui.horizontal(|ui| {
        theme::status_dot(
            ui,
            if crate::deps::dlss_present() { theme::MINT } else { theme::GOLD },
            if crate::deps::dlss_present() {
                tr(lang, "DLSS instalado", "DLSS installed")
            } else {
                tr(lang, "DLSS não instalado", "DLSS not installed")
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.dep_rx.is_none() && theme::pill(ui, tr(lang, "Baixar DLSS", "Download DLSS"), false).clicked() {
                app.download_dlss();
            }
        });
    });
    let xess_ok = crate::deps::xess_present(app.settings.xess_dir.as_deref());
    let xess_fg_ok = crate::deps::xess_fg_present(app.settings.xess_dir.as_deref());
    ui.horizontal(|ui| {
        theme::status_dot(
            ui,
            if xess_fg_ok {
                theme::MINT
            } else if xess_ok {
                theme::GOLD
            } else {
                theme::FAINT
            },
            if xess_fg_ok {
                tr(lang, "XeSS 3.0.2 (SR + FG) instalado", "XeSS 3.0.2 (SR + FG) installed")
            } else if xess_ok {
                tr(lang, "XeSS SR instalado (FG ausente)", "XeSS SR installed (FG missing)")
            } else {
                tr(lang, "XeSS (libxess.dll ausente)", "XeSS (libxess.dll missing)")
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.dep_rx.is_none()
                && theme::pill(
                    ui,
                    if xess_fg_ok {
                        tr(lang, "Reinstalar XeSS", "Reinstall XeSS")
                    } else {
                        tr(lang, "Baixar XeSS", "Download XeSS")
                    },
                    false,
                )
                .clicked()
            {
                app.download_xess();
            }
            if theme::pill(ui, tr(lang, "Pasta...", "Folder..."), false).clicked() {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title(tr(lang, "Selecione a pasta com libxess.dll", "Select folder with libxess.dll"))
                    .pick_folder()
                {
                    app.settings.xess_dir = Some(dir);
                    app.settings.save();
                }
            }
            if theme::pill(ui, tr(lang, "Abrir pasta", "Open folder"), false).clicked() {
                let target = crate::deps::xess_dir(app.settings.xess_dir.as_deref())
                    .unwrap_or_else(crate::deps::xess_default_dir);
                let _ = std::fs::create_dir_all(&target);
                app.open_folder(&target);
            }
        });
    });
}

fn truncate_middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_owned();
    }
    let keep = max.saturating_sub(3);
    let head = keep / 2;
    let tail = keep - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    format!("{start}...{end}")
}

