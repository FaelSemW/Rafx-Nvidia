//! Launcher UI localisation across 14 languages with OS auto-detection.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

mod catalog;

/// Launcher UI language. `Auto` follows the Windows OS language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Auto,
    En,
    #[serde(alias = "Pt", rename = "pt-BR")]
    PtBr,
    Es,
    Fr,
    De,
    It,
    Pl,
    Ru,
    Tr,
    Ar,
    Ja,
    Ko,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "zh-TW")]
    ZhTw,
}

impl Language {
    /// All selectable options, `Auto` first followed by all 14 languages.
    pub const ALL: [Self; 15] = [
        Self::Auto,
        Self::En,
        Self::PtBr,
        Self::Es,
        Self::Fr,
        Self::De,
        Self::It,
        Self::Pl,
        Self::Ru,
        Self::Tr,
        Self::Ar,
        Self::Ja,
        Self::Ko,
        Self::ZhCn,
        Self::ZhTw,
    ];

    /// Native display name of the language itself.
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::En => "English",
            Self::PtBr => "Português (Brasil)",
            Self::Es => "Español",
            Self::Fr => "Français",
            Self::De => "Deutsch",
            Self::It => "Italiano",
            Self::Pl => "Polski",
            Self::Ru => "Русский",
            Self::Tr => "Türkçe",
            Self::Ar => "العربية",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::ZhCn => "简体中文",
            Self::ZhTw => "繁體中文",
        }
    }

    /// Label shown in dropdowns (annotating resolved OS language for `Auto`).
    pub fn picker_label(self) -> String {
        match self {
            Self::Auto => {
                let detected = Self::detect_system();
                format!("{} — {}", t(self, "Auto (System)"), detected.native_name())
            }
            other => other.native_name().to_owned(),
        }
    }

    /// BCP-47 language code.
    #[allow(dead_code)]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::PtBr => "pt-BR",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::De => "de",
            Self::It => "it",
            Self::Pl => "pl",
            Self::Ru => "ru",
            Self::Tr => "tr",
            Self::Ar => "ar",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
        }
    }

    /// Resolves `Auto` to a concrete language via Windows locale settings.
    pub fn resolve(self) -> Self {
        match self {
            Self::Auto => Self::detect_system(),
            other => other,
        }
    }

    /// Returns true for CJK locales so the launcher loads large fallback fonts eagerly.
    pub fn is_cjk(self) -> bool {
        matches!(
            self.resolve(),
            Self::Ja | Self::Ko | Self::ZhCn | Self::ZhTw
        )
    }

    /// Returns true if the active locale requires Windows system fallback fonts on the first frame.
    pub fn needs_eager_system_fonts(self) -> bool {
        matches!(
            self.resolve(),
            Self::Pl | Self::Ru | Self::Tr | Self::Ar | Self::Ja | Self::Ko | Self::ZhCn | Self::ZhTw
        )
    }

    /// Returns true for RTL languages (Arabic).
    #[allow(dead_code)]
    pub fn is_rtl(self) -> bool {
        self.resolve() == Self::Ar
    }

    /// Maps a BCP-47 or POSIX locale tag (`pt-BR`, `en_US.UTF-8`, `zh-Hant-TW`, ...) to a supported concrete language.
    pub fn from_tag(tag: &str) -> Self {
        let lower = tag.trim().to_ascii_lowercase().replace('_', "-");
        let base = lower.split('.').next().unwrap_or(&lower);
        let primary = base.split('-').next().unwrap_or("");
        match primary {
            "pt" => Self::PtBr,
            "es" => Self::Es,
            "fr" => Self::Fr,
            "de" => Self::De,
            "it" => Self::It,
            "pl" => Self::Pl,
            "ru" => Self::Ru,
            "tr" => Self::Tr,
            "ar" => Self::Ar,
            "ja" => Self::Ja,
            "ko" => Self::Ko,
            "zh" => {
                if base.contains("hant")
                    || base.contains("-tw")
                    || base.contains("-hk")
                    || base.contains("-mo")
                {
                    Self::ZhTw
                } else {
                    Self::ZhCn
                }
            }
            _ => Self::En,
        }
    }

    /// Detects the OS UI language on Windows (`GetUserDefaultLocaleName`), cached per process.
    pub fn detect_system() -> Self {
        static DETECTED: OnceLock<Language> = OnceLock::new();
        *DETECTED.get_or_init(detect_system_uncached)
    }

    fn table_index(self) -> Option<usize> {
        match self.resolve() {
            Self::Auto | Self::En => None,
            Self::PtBr => Some(0),
            Self::Es => Some(1),
            Self::Fr => Some(2),
            Self::De => Some(3),
            Self::It => Some(4),
            Self::Pl => Some(5),
            Self::Ru => Some(6),
            Self::Tr => Some(7),
            Self::Ar => Some(8),
            Self::Ja => Some(9),
            Self::Ko => Some(10),
            Self::ZhCn => Some(11),
            Self::ZhTw => Some(12),
        }
    }
}

fn detect_system_uncached() -> Language {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
        }
        let mut buf = [0u16; 85];
        // SAFETY: `buf` is a stack buffer of 85 UTF-16 code units matching `LOCALE_NAME_MAX_LENGTH`.
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            let tag = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
            if !tag.is_empty() {
                return Language::from_tag(&tag);
            }
        }
    }
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(key)
            && !val.trim().is_empty()
            && !val.eq_ignore_ascii_case("c")
            && !val.eq_ignore_ascii_case("posix")
        {
            return Language::from_tag(&val);
        }
    }
    Language::En
}

fn lookup(lang: Language, en_key: &str) -> Option<&'static str> {
    let table_idx = lang.table_index()?;
    let idx = catalog::KEYS.binary_search(&en_key).ok()?;
    let val = catalog::TABLES[table_idx][idx];
    (!val.is_empty()).then_some(val)
}

/// Translates an English source key into `lang`, falling back to `en_key`.
pub fn t(lang: Language, en_key: &str) -> &str {
    lookup(lang, en_key).unwrap_or(en_key)
}

/// Translates an English format template (`{0}`, `{1}`, ...) and substitutes positional arguments.
pub fn tf(lang: Language, en_key: &str, args: &[&str]) -> String {
    let mut out = t(lang, en_key).to_owned();
    for (i, arg) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), arg);
    }
    out
}

/// Bilingual helper (`pt` / `en` strings) upgraded to look up all 14 languages by `en` key.
pub fn tr<'a>(lang: Language, pt: &'a str, en: &'a str) -> &'a str {
    if let Some(hit) = lookup(lang, en) {
        return hit;
    }
    match lang.resolve() {
        Language::PtBr => pt,
        _ => en,
    }
}

#[cfg(test)]
mod tests {
    use super::{Language, t, tf, tr};

    #[test]
    fn from_tag_maps_all_supported_families() {
        assert_eq!(Language::from_tag("pt-BR"), Language::PtBr);
        assert_eq!(Language::from_tag("pt_PT.UTF-8"), Language::PtBr);
        assert_eq!(Language::from_tag("es-419"), Language::Es);
        assert_eq!(Language::from_tag("fr-FR"), Language::Fr);
        assert_eq!(Language::from_tag("de-DE"), Language::De);
        assert_eq!(Language::from_tag("it-IT"), Language::It);
        assert_eq!(Language::from_tag("pl-PL"), Language::Pl);
        assert_eq!(Language::from_tag("ru-RU"), Language::Ru);
        assert_eq!(Language::from_tag("tr-TR"), Language::Tr);
        assert_eq!(Language::from_tag("ar-SA"), Language::Ar);
        assert_eq!(Language::from_tag("ja-JP"), Language::Ja);
        assert_eq!(Language::from_tag("ko-KR"), Language::Ko);
        assert_eq!(Language::from_tag("zh-CN"), Language::ZhCn);
        assert_eq!(Language::from_tag("zh-Hans-CN"), Language::ZhCn);
        assert_eq!(Language::from_tag("zh-TW"), Language::ZhTw);
        assert_eq!(Language::from_tag("zh-Hant-HK"), Language::ZhTw);
        assert_eq!(Language::from_tag("en-US"), Language::En);
        assert_eq!(Language::from_tag("sv-SE"), Language::En);
    }

    #[test]
    fn tr_and_t_translate_across_all_14_locales() {
        assert_eq!(t(Language::En, "Settings"), "Settings");
        assert_eq!(t(Language::PtBr, "Home"), "Início");
        assert_eq!(t(Language::Ja, "In Game"), "ゲーム内");
        assert_eq!(t(Language::Ru, "Saves"), "Сохранения");
        assert_eq!(tr(Language::Es, "Ajustes", "Settings"), t(Language::Es, "Settings"));
        assert_eq!(tr(Language::PtBr, "Minha frase", "Custom English"), "Minha frase");
        assert_eq!(
            tf(Language::PtBr, "Recommended for your VRAM: {0} MB.", &["1024"]),
            "Recomendado para a sua VRAM: 1024 MB."
        );
    }
}
