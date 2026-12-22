//! Overlay colour palette ("roxo dark fofo" Kuromi default + launcher overrides).

/// 8-bit sRGB colour triplet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Self([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    }

    pub fn parse(value: &str) -> Option<Self> {
        let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().map(Self::hex)
    }

    fn luminance(self) -> f64 {
        let [r, g, b] = self.0.map(|channel| {
            let c = f64::from(channel) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Ensures legible foreground ink (`>= 4.5:1`) on `fill`.
    pub fn readable_on(self, fill: Self) -> Self {
        let black = Self::hex(0x0d0815);
        if self.contrast(fill) >= 4.5 {
            self
        } else if black.contrast(fill) >= 4.5 {
            black
        } else {
            Self::hex(0xffffff)
        }
    }

    /// Linearly interpolates between `self` and `to` by `t` (`0.0..=1.0`).
    pub fn mix(self, to: Rgb, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self(std::array::from_fn(|i| {
            let (a, b) = (f32::from(self.0[i]), f32::from(to.0[i]));
            (a + (b - a) * t).round().clamp(0.0, 255.0) as u8
        }))
    }

    pub const fn bytes(self) -> [u8; 3] {
        self.0
    }
}

/// Complete colour palette for F9, F10, and top status banners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub bg: Rgb,
    pub panel: Rgb,
    pub surface: Rgb,
    pub hover: Rgb,
    pub line: Rgb,
    pub line_strong: Rgb,
    pub fg: Rgb,
    pub muted: Rgb,
    pub subtle: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub on_warn: Rgb,
    pub danger: Rgb,
}

impl Theme {
    /// Kuromi dark-purple default ("roxo dark fofo").
    pub const RAFX: Self = Self {
        bg: Rgb::hex(0x0d0815),
        panel: Rgb::hex(0x160f23),
        surface: Rgb::hex(0x211732),
        hover: Rgb::hex(0x2a1d40),
        line: Rgb::hex(0x2e2144),
        line_strong: Rgb::hex(0x4b366e),
        fg: Rgb::hex(0xf5effb),
        muted: Rgb::hex(0xc3abec),
        subtle: Rgb::hex(0x8c78b0),
        accent: Rgb::hex(0xf4a3c8),
        on_accent: Rgb::hex(0x160a18),
        ok: Rgb::hex(0x93e6c2),
        warn: Rgb::hex(0xf3c874),
        on_warn: Rgb::hex(0x190e16),
        danger: Rgb::hex(0xf4829c),
    };

    pub const EMBER: Self = Self {
        bg: Rgb::hex(0x0c0b0a),
        panel: Rgb::hex(0x141210),
        surface: Rgb::hex(0x1c1917),
        hover: Rgb::hex(0x26221f),
        line: Rgb::hex(0x2a2522),
        line_strong: Rgb::hex(0x433b35),
        fg: Rgb::hex(0xf5f2ee),
        muted: Rgb::hex(0xa89f96),
        subtle: Rgb::hex(0x6e665f),
        accent: Rgb::hex(0xf59e0b),
        on_accent: Rgb::hex(0x0c0b0a),
        ok: Rgb::hex(0x22c55e),
        warn: Rgb::hex(0xf59e0b),
        on_warn: Rgb::hex(0x0c0b0a),
        danger: Rgb::hex(0xef4444),
    };

    pub const OBSIDIAN: Self = Self {
        bg: Rgb::hex(0x090b10),
        panel: Rgb::hex(0x10131c),
        surface: Rgb::hex(0x171b27),
        hover: Rgb::hex(0x1f2536),
        line: Rgb::hex(0x232a3b),
        line_strong: Rgb::hex(0x37415b),
        fg: Rgb::hex(0xf2f4f8),
        muted: Rgb::hex(0x98a2b3),
        subtle: Rgb::hex(0x606b7f),
        accent: Rgb::hex(0x38bdf8),
        on_accent: Rgb::hex(0x090b10),
        ok: Rgb::hex(0x34d399),
        warn: Rgb::hex(0xfbbf24),
        on_warn: Rgb::hex(0x090b10),
        danger: Rgb::hex(0xf87171),
    };

    pub const PAPER: Self = Self {
        bg: Rgb::hex(0xf5f2ec),
        panel: Rgb::hex(0xede9e1),
        surface: Rgb::hex(0xe3ded3),
        hover: Rgb::hex(0xd8d2c5),
        line: Rgb::hex(0xcac3b5),
        line_strong: Rgb::hex(0xa89f8e),
        fg: Rgb::hex(0x1c1917),
        muted: Rgb::hex(0x57534e),
        subtle: Rgb::hex(0x78716c),
        accent: Rgb::hex(0xb45309),
        on_accent: Rgb::hex(0xffffff),
        ok: Rgb::hex(0x15803d),
        warn: Rgb::hex(0xb45309),
        on_warn: Rgb::hex(0xffffff),
        danger: Rgb::hex(0xb91c1c),
    };

    pub const INK: Self = Self {
        bg: Rgb::hex(0x050507),
        panel: Rgb::hex(0x0e0e13),
        surface: Rgb::hex(0x181820),
        hover: Rgb::hex(0x22222d),
        line: Rgb::hex(0x262633),
        line_strong: Rgb::hex(0x3d3d52),
        fg: Rgb::hex(0xfafafa),
        muted: Rgb::hex(0xa1a1aa),
        subtle: Rgb::hex(0x71717a),
        accent: Rgb::hex(0xe4e4e7),
        on_accent: Rgb::hex(0x050507),
        ok: Rgb::hex(0x4ade80),
        warn: Rgb::hex(0xfacc15),
        on_warn: Rgb::hex(0x050507),
        danger: Rgb::hex(0xf87171),
    };

    /// Boosts muted/subtle contrast when backdrop translucency lets game pixels show through.
    pub fn for_opacity(self, percent: u32) -> Self {
        let clamped = percent.clamp(40, 100);
        let boost = if clamped < 85 { (85 - clamped) as f32 / 45.0 } else { 0.0 };
        Self {
            muted: self.muted.mix(self.fg, boost * 0.65),
            subtle: self.subtle.mix(self.fg, boost * 0.50),
            ..self
        }
    }

    /// Backdrop alpha byte (`0..=255`) from user `overlay_opacity` (`40..=100`).
    pub fn backdrop_alpha(percent: u32) -> u8 {
        let p = percent.clamp(40, 100) as f32 / 100.0;
        (p * 255.0).round().clamp(100.0, 255.0) as u8
    }

    /// Parses preset names (`rafx`, `kuromi`, `ember`, `obsidian`, `paper`, `ink`)
    /// and `;key=hex` token overrides (supporting both CSS-style and short token names).
    pub fn parse(spec: &str) -> Self {
        let mut base = Self::RAFX;
        for part in spec.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some((k, v)) = part.split_once('=') {
                let Some(color) = Rgb::parse(v) else {
                    continue;
                };
                match k.trim().to_ascii_lowercase().as_str() {
                    "bg" => base.bg = color,
                    "panel" | "bg-elevated" | "elevated" => base.panel = color,
                    "surface" => base.surface = color,
                    "hover" | "surface-hover" => base.hover = color,
                    "line" | "border" => base.line = color,
                    "line_strong" | "line-strong" | "border-strong" => base.line_strong = color,
                    "fg" | "text" => base.fg = color,
                    "muted" | "fg-muted" => base.muted = color,
                    "subtle" | "fg-subtle" | "dim" => base.subtle = color,
                    "accent" => {
                        base.accent = color;
                        base.on_accent = Self::RAFX.on_accent.readable_on(color);
                    }
                    "on_accent" | "on-accent" => base.on_accent = color,
                    "ok" | "good" => base.ok = color,
                    "warn" => {
                        base.warn = color;
                        base.on_warn = Self::RAFX.on_warn.readable_on(color);
                    }
                    "danger" | "bad" => base.danger = color,
                    _ => {}
                }
            } else {
                base = match part.to_ascii_lowercase().as_str() {
                    "rafx" | "kuromi" => Self::RAFX,
                    "ember" => Self::EMBER,
                    "obsidian" | "slate" | "cobalt" => Self::OBSIDIAN,
                    "paper" => Self::PAPER,
                    "ink" => Self::INK,
                    _ => Self::RAFX,
                };
            }
        }
        base
    }

    pub fn from_env() -> Self {
        match std::env::var("RAFX_OVERLAY_THEME") {
            Ok(spec) if !spec.trim().is_empty() => Self::parse(&spec),
            _ => Self::RAFX,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_defaults_to_kuromi_and_applies_runner_overrides() {
        let def = Theme::parse("");
        assert_eq!(def.bg, Rgb::hex(0x0d0815));
        assert_eq!(def.accent, Rgb::hex(0xf4a3c8));

        let custom = Theme::parse(
            "bg=0d0815;bg-elevated=1a1127;surface=211732;surface-hover=2a1d40;accent=c3abec",
        );
        assert_eq!(custom.panel, Rgb::hex(0x1a1127));
        assert_eq!(custom.hover, Rgb::hex(0x2a1d40));
        assert_eq!(custom.accent, Rgb::hex(0xc3abec));
    }
}
