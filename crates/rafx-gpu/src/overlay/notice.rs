//! Top-of-screen progress banners and performance alerts.

use super::canvas::Canvas;
use super::geometry::Rect;
use super::perf_view::Limiter;
use super::text::{self, Face};
use super::theme::{Rgb, Theme};
use super::widgets;

/// Transient or diagnostic notice rendered centered near the top edge.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Progress {
        title: String,
        made: u64,
        of: u64,
    },
    Alert {
        limiter: Limiter,
    },
    Banner {
        title: String,
        detail: String,
        critical: bool,
    },
}

impl Notice {
    pub fn draw(&self, theme: Theme, opacity_percent: u32, scale: f32) -> Canvas {
        let themed = theme.for_opacity(opacity_percent);
        let bg_alpha = Theme::backdrop_alpha(opacity_percent) as f32 / 255.0;
        let w = match self {
            Self::Progress { .. } => 344.0,
            Self::Alert { .. } | Self::Banner { .. } => 436.0,
        };
        let detail_lines = |detail: &str| -> usize {
            if detail.is_empty() {
                0
            } else {
                text::wrap(Face::Regular, 11.5, detail, w - 44.0).len().clamp(1, 3)
            }
        };
        let h = match self {
            Self::Progress { .. } => 62.0,
            Self::Alert { limiter } => {
                let n = detail_lines(&limiter.detail);
                if n == 0 { 44.0 } else { 36.0 + (n as f32) * 16.0 + 10.0 }
            }
            Self::Banner { detail, .. } => {
                let n = detail_lines(detail);
                if n == 0 { 44.0 } else { 36.0 + (n as f32) * 16.0 + 10.0 }
            }
        };

        let mut canvas = Canvas::new(w, h, scale);
        let frame = Rect::new(1.0, 1.0, w - 2.0, h - 2.0);
        widgets::panel_chrome(&mut canvas, frame, 11.0, themed, bg_alpha, true);

        match self {
            Self::Progress { title, made, of } => {
                canvas.draw_sparkle(16.0, 20.0, 4.8, themed.accent, 0.95);
                let count = if *of > 0 {
                    format!("{made} / {of}")
                } else {
                    format!("{made}")
                };
                let cw = text::measure(Face::Bold, 12.5, &count);
                text::draw_elided(
                    &mut canvas,
                    Face::SemiBold,
                    12.5,
                    28.0,
                    13.0,
                    w - 44.0 - cw,
                    themed.fg,
                    1.0,
                    title,
                );
                text::draw(
                    &mut canvas,
                    Face::Bold,
                    12.5,
                    w - 16.0 - cw,
                    13.0,
                    themed.accent,
                    1.0,
                    &count,
                );

                let bar = Rect::new(14.0, 39.0, w - 28.0, 8.0);
                canvas.fill_rounded_rect(bar, 4.0, themed.surface, 1.0);
                canvas.stroke_rounded_rect(bar, 4.0, 1.0, themed.line, 0.9);
                let frac = if *of == 0 {
                    1.0
                } else {
                    (*made as f32 / *of as f32).clamp(0.0, 1.0)
                };
                if frac > 0.005 {
                    let fill_w = (bar.w * frac).max(8.0);
                    canvas.fill_rounded_rect(Rect::new(bar.x, bar.y, fill_w, bar.h), 4.0, themed.accent, 1.0);
                }
            }
            Self::Alert { limiter } => {
                draw_alert(&mut canvas, w, themed, limiter.reason, &limiter.detail, limiter.critical);
            }
            Self::Banner { title, detail, critical } => {
                draw_alert(&mut canvas, w, themed, title, detail, *critical);
            }
        }
        canvas
    }
}

fn draw_alert(canvas: &mut Canvas, w: f32, theme: Theme, title: &str, detail: &str, critical: bool) {
    let badge_col: Rgb = if critical { theme.danger } else { theme.warn };
    canvas.fill_circle(17.0, 21.0, 4.5, badge_col, 1.0);
    text::draw_elided(
        canvas,
        Face::Bold,
        13.0,
        29.0,
        13.0,
        w - 44.0,
        badge_col,
        1.0,
        title,
    );
    if !detail.is_empty() {
        let lines = text::wrap(Face::Regular, 11.5, detail, w - 44.0);
        for (idx, line) in lines.iter().take(3).enumerate() {
            text::draw(
                canvas,
                Face::Regular,
                11.5,
                29.0,
                34.0 + (idx as f32) * 16.0,
                theme.muted,
                1.0,
                line,
            );
        }
    }
}
