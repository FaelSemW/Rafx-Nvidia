//! Launcher UI localisation helpers (`Português` / `English`).

use eframe::egui;

use crate::settings::{Language, Settings};
use crate::theme;

/// Picks the string matching `lang`.
pub const fn tr(lang: Language, pt: &'static str, en: &'static str) -> &'static str {
    match lang {
        Language::Pt => pt,
        Language::En => en,
    }
}

/// Renders a two-choice language switcher (`labels`: `[PT label, EN label]`) and saves on change.
pub fn language_switcher(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    labels: [&str; 2],
    width_each: f32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        for (lang, label) in [(Language::Pt, labels[0]), (Language::En, labels[1])] {
            if theme::segment(ui, label, settings.language == lang, width_each).clicked()
                && settings.language != lang
            {
                settings.language = lang;
                settings.save();
                changed = true;
            }
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::tr;
    use crate::settings::Language;

    #[test]
    fn tr_selects_requested_language() {
        assert_eq!(tr(Language::Pt, "Ajustes", "Settings"), "Ajustes");
        assert_eq!(tr(Language::En, "Ajustes", "Settings"), "Settings");
    }
}
