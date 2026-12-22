//! Shared vector widgets ("roxo dark fofo" Kuromi emblem, sparkles, keycaps, switches, sliders, bars).

use super::canvas::Canvas;
use super::geometry::Rect;
use super::text::{self, Face};
use super::theme::{Rgb, Theme};

/// Draws the Kuromi-inspired dark-purple cute RAFX emblem inside `rect`.
pub fn logo(canvas: &mut Canvas, rect: Rect, theme: Theme) {
    let s = (rect.w.min(rect.h) / 28.0).max(0.5);
    let ox = rect.x + (rect.w - 28.0 * s) * 0.5;
    let oy = rect.y + (rect.h - 28.0 * s) * 0.5;

    // Rounded badge backdrop
    canvas.fill_rounded_rect(rect, 7.0, theme.surface, 1.0);
    canvas.stroke_rounded_rect(rect, 7.0, 1.1, theme.accent, 0.72);

    // Cute pointed hood ears (left & right) + head silhouette
    let hood = Rgb::hex(0x0b0612);
    canvas.fill_triangle(
        [ox + 5.5 * s, oy + 14.0 * s],
        [ox + 4.5 * s, oy + 4.5 * s],
        [ox + 12.0 * s, oy + 9.0 * s],
        hood,
        1.0,
    );
    canvas.fill_triangle(
        [ox + 22.5 * s, oy + 14.0 * s],
        [ox + 23.5 * s, oy + 4.5 * s],
        [ox + 16.0 * s, oy + 9.0 * s],
        hood,
        1.0,
    );
    // Ear pom tips (pink accent!)
    canvas.fill_circle(ox + 4.6 * s, oy + 4.7 * s, 1.6 * s, theme.accent, 1.0);
    canvas.fill_circle(ox + 23.4 * s, oy + 4.7 * s, 1.6 * s, theme.accent, 1.0);

    // Hood & cute face oval
    canvas.fill_rounded_rect(
        Rect::new(ox + 5.8 * s, oy + 7.2 * s, 16.4 * s, 15.2 * s),
        7.5 * s,
        hood,
        1.0,
    );
    canvas.fill_rounded_rect(
        Rect::new(ox + 8.0 * s, oy + 12.4 * s, 12.0 * s, 8.8 * s),
        4.4 * s,
        Rgb::hex(0xfaf4ff),
        0.98,
    );
    // Rosy pink cheeks + bright dark eyes + forehead 4-point gem
    canvas.fill_circle(ox + 9.8 * s, oy + 18.2 * s, 1.15 * s, theme.accent, 0.72);
    canvas.fill_circle(ox + 18.2 * s, oy + 18.2 * s, 1.15 * s, theme.accent, 0.72);
    canvas.fill_circle(ox + 11.2 * s, oy + 16.3 * s, 1.2 * s, Rgb::hex(0x160a1f), 1.0);
    canvas.fill_circle(ox + 16.8 * s, oy + 16.3 * s, 1.2 * s, Rgb::hex(0x160a1f), 1.0);
    canvas.draw_sparkle(ox + 14.0 * s, oy + 10.2 * s, 2.35 * s, theme.accent, 1.0);
}

/// Paints rounded dark-purple card frame with subtle top sheen, border, and optional subtle corner sparkle.
pub fn panel_chrome(canvas: &mut Canvas, rect: Rect, radius: f32, theme: Theme, bg_alpha: f32, sparkle: bool) {
    canvas.fill_rounded_rect(rect, radius, theme.bg, bg_alpha);
    // Subtle inner top glow band
    let glow_rect = Rect::new(rect.x + 1.5, rect.y + 1.5, (rect.w - 3.0).max(0.0), 34.0_f32.min(rect.h * 0.35));
    canvas.fill_rounded_rect(glow_rect, (radius - 1.5).max(1.0), theme.panel, (bg_alpha * 0.45).min(0.6));
    canvas.stroke_rounded_rect(rect, radius, 1.1, theme.line_strong, 0.85);
    if sparkle && rect.w > 80.0 && rect.h > 40.0 {
        canvas.draw_sparkle(rect.right() - 12.0, rect.y + 12.0, 4.0, theme.accent, 0.38);
    }
}

pub fn draw_card(canvas: &mut Canvas, rect: Rect, radius: f32, theme: Theme, bg_alpha: f32) {
    canvas.fill_rounded_rect(rect, radius, theme.panel, bg_alpha);
    canvas.stroke_rounded_rect(rect, radius, 1.0, theme.line, 0.9);
}

/// Pill switch control.
pub fn draw_switch(canvas: &mut Canvas, rect: Rect, on: bool, hovered: bool, disabled: bool, theme: Theme) {
    let pill = Rect::new(rect.right() - 40.0, rect.y + (rect.h - 20.0) * 0.5, 40.0, 20.0);
    let alpha = if disabled { 0.45 } else { 1.0 };
    let fill = if on {
        theme.accent
    } else if hovered {
        theme.hover
    } else {
        theme.surface
    };
    canvas.fill_rounded_rect(pill, 10.0, fill, alpha);
    canvas.stroke_rounded_rect(
        pill,
        10.0,
        1.0,
        if on { theme.accent } else if hovered { theme.line_strong } else { theme.line },
        alpha,
    );
    let knob_x = if on { pill.right() - 10.0 } else { pill.x + 10.0 };
    let knob_col = if on { theme.on_accent } else { theme.muted };
    canvas.fill_circle(knob_x, pill.y + 10.0, 6.2, knob_col, alpha);
}

/// Slider control with track + active accent fill + knob + formatted text value on the left.
pub fn draw_slider(
    canvas: &mut Canvas,
    track: Rect,
    fraction: f32,
    value_text: &str,
    hovered: bool,
    active: bool,
    disabled: bool,
    theme: Theme,
) {
    let alpha = if disabled { 0.45 } else { 1.0 };
    let vw = text::measure(Face::SemiBold, 12.5, value_text);
    text::draw(
        canvas,
        Face::SemiBold,
        12.5,
        track.x - vw - 10.0,
        track.y + (track.h - 15.0) * 0.5,
        if active { theme.accent } else { theme.fg },
        alpha,
        value_text,
    );

    let bar = Rect::new(track.x, track.y + (track.h - 6.0) * 0.5, track.w, 6.0);
    canvas.fill_rounded_rect(bar, 3.0, theme.surface, alpha);
    canvas.stroke_rounded_rect(bar, 3.0, 1.0, theme.line, alpha * 0.8);

    let f = fraction.clamp(0.0, 1.0);
    if f > 0.005 {
        let filled = Rect::new(bar.x, bar.y, (bar.w * f).max(6.0), bar.h);
        canvas.fill_rounded_rect(filled, 3.0, theme.accent, alpha);
    }

    let kx = bar.x + bar.w * f;
    let ky = bar.y + 3.0;
    let kr = if active { 7.5 } else if hovered { 6.8 } else { 5.8 };
    canvas.fill_circle(kx, ky, kr + 1.5, theme.bg, alpha * 0.7);
    canvas.fill_circle(kx, ky, kr, if active || hovered { theme.fg } else { theme.accent }, alpha);
}

/// Stepper control (`<  value  >`), plus subtle step dots when `count <= 8`.
#[allow(clippy::too_many_arguments)]
pub fn draw_stepper(
    canvas: &mut Canvas,
    rect: Rect,
    value: &str,
    index: usize,
    count: usize,
    hover_prev: bool,
    hover_next: bool,
    disabled: bool,
    theme: Theme,
) -> (Rect, Rect) {
    let alpha = if disabled { 0.45 } else { 1.0 };
    let btn_w = 24.0;
    let btn_h = rect.h.min(24.0);
    let by = rect.y + (rect.h - btn_h) * 0.5;
    let prev = Rect::new(rect.x, by, btn_w, btn_h);
    let next = Rect::new(rect.right() - btn_w, by, btn_w, btn_h);

    for (btn, glyph, hov) in [(prev, "<", hover_prev), (next, ">", hover_next)] {
        canvas.fill_rounded_rect(btn, 6.0, if hov && !disabled { theme.hover } else { theme.surface }, alpha);
        canvas.stroke_rounded_rect(btn, 6.0, 1.0, if hov && !disabled { theme.accent } else { theme.line }, alpha);
        let gw = text::measure(Face::Bold, 13.0, glyph);
        text::draw(
            canvas,
            Face::Bold,
            13.0,
            btn.x + (btn.w - gw) * 0.5,
            btn.y + (btn.h - 15.0) * 0.5,
            if hov && !disabled { theme.accent } else { theme.muted },
            alpha,
            glyph,
        );
    }

    let mid_x = prev.right() + 6.0;
    let mid_w = (next.x - 6.0 - mid_x).max(20.0);
    let has_dots = (2..=8).contains(&count);
    let text_y = rect.y + (rect.h - 15.0) * 0.5 - if has_dots { 3.0 } else { 0.0 };
    let vw = text::measure(Face::SemiBold, 12.5, value).min(mid_w);
    text::draw_elided(
        canvas,
        Face::SemiBold,
        12.5,
        mid_x + (mid_w - vw) * 0.5,
        text_y,
        mid_w,
        theme.fg,
        alpha,
        value,
    );

    if has_dots {
        let dot_gap = 7.0;
        let total_w = (count - 1) as f32 * dot_gap;
        let start_x = mid_x + (mid_w - total_w) * 0.5;
        let dot_y = rect.y + rect.h - 4.0;
        for i in 0..count {
            let active = i == index;
            canvas.fill_circle(
                start_x + i as f32 * dot_gap,
                dot_y,
                if active { 2.2 } else { 1.5 },
                if active { theme.accent } else { theme.line_strong },
                alpha,
            );
        }
    }

    (prev, next)
}

/// Interactive pill/key badge for Key bindings or Action buttons.
pub fn draw_action_pill(
    canvas: &mut Canvas,
    rect: Rect,
    text_str: &str,
    listening: bool,
    hovered: bool,
    disabled: bool,
    theme: Theme,
) {
    let alpha = if disabled { 0.45 } else { 1.0 };
    let bg = if listening {
        theme.accent
    } else if hovered && !disabled {
        theme.hover
    } else {
        theme.surface
    };
    let fg = if listening { theme.on_accent } else { theme.fg };
    let border = if listening || (hovered && !disabled) { theme.accent } else { theme.line_strong };
    let pill_h = rect.h.min(24.0);
    let pill = Rect::new(rect.x, rect.y + (rect.h - pill_h) * 0.5, rect.w, pill_h);
    canvas.fill_rounded_rect(pill, 6.0, bg, alpha);
    canvas.stroke_rounded_rect(pill, 6.0, 1.0, border, alpha);
    let max_tw = (pill.w - 14.0).max(12.0);
    let tw = text::measure(Face::SemiBold, 12.0, text_str).min(max_tw);
    text::draw_elided(
        canvas,
        Face::SemiBold,
        12.0,
        pill.x + (pill.w - tw) * 0.5,
        pill.y + (pill.h - 14.0) * 0.5,
        max_tw,
        fg,
        alpha,
        text_str,
    );
}

/// Rounded keycap legend in the F10 footer (`keys`, `action`). Returns total drawn width.
pub fn draw_key_hint(
    canvas: &mut Canvas,
    x: f32,
    y: f32,
    keys: &[&str],
    label: &str,
    theme: Theme,
) -> f32 {
    let mut cx = x;
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            cx += 3.0;
        }
        let kw = text::measure(Face::Bold, 11.0, key) + 12.0;
        let cap = Rect::new(cx, y, kw, 20.0);
        canvas.fill_rounded_rect(cap, 5.0, theme.surface, 1.0);
        canvas.stroke_rounded_rect(cap, 5.0, 1.0, theme.line_strong, 1.0);
        text::draw(canvas, Face::Bold, 11.0, cx + 6.0, y + 3.5, theme.fg, 1.0, key);
        cx += kw;
    }
    cx += 6.0;
    let lw = text::draw(canvas, Face::Regular, 11.5, cx, y + 3.2, theme.muted, 1.0, label);
    (cx + lw) - x
}
