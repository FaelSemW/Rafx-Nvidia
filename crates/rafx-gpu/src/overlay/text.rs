//! Embedded proportional `ab_glyph` typography measurement, wrapping, and rasterization.

use std::sync::OnceLock;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

use super::canvas::Canvas;
use super::theme::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Regular,
    SemiBold,
    Bold,
    Heading,
    ItalicBlack,
}

struct Fonts {
    regular: FontRef<'static>,
    semibold: FontRef<'static>,
    bold: FontRef<'static>,
    heading: FontRef<'static>,
    italic_black: FontRef<'static>,
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| Fonts {
        regular: FontRef::try_from_slice(include_bytes!("assets/Regular.ttf")).expect("Regular.ttf"),
        semibold: FontRef::try_from_slice(include_bytes!("assets/SemiBold.ttf")).expect("SemiBold.ttf"),
        bold: FontRef::try_from_slice(include_bytes!("assets/Bold.ttf")).expect("Bold.ttf"),
        heading: FontRef::try_from_slice(include_bytes!("assets/Heading.ttf")).expect("Heading.ttf"),
        italic_black: FontRef::try_from_slice(include_bytes!("assets/ItalicBlack.ttf")).expect("ItalicBlack.ttf"),
    })
}

fn font_ref(face: Face) -> &'static FontRef<'static> {
    let f = fonts();
    match face {
        Face::Regular => &f.regular,
        Face::SemiBold => &f.semibold,
        Face::Bold => &f.bold,
        Face::Heading => &f.heading,
        Face::ItalicBlack => &f.italic_black,
    }
}

/// Maps any Unicode codepoint that might appear in localized strings onto ASCII
/// equivalents when the compact subset fonts lack a glyph.
fn glyph_char<'a>(font: &impl Font, ch: char) -> char {
    if font.glyph_id(ch).0 != 0 {
        return ch;
    }
    match ch {
        '×' => 'x',
        '—' | '–' => '-',
        '‹' => '<',
        '›' => '>',
        '•' | '·' => '*',
        '…' => '.',
        _ => ch,
    }
}

pub fn measure(face: Face, size: f32, text: &str) -> f32 {
    let font = font_ref(face);
    let scaled = font.as_scaled(PxScale::from(size));
    let mut width = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let g = font.glyph_id(glyph_char(font, ch));
        if let Some(p) = prev {
            width += scaled.kern(p, g);
        }
        width += scaled.h_advance(g);
        prev = Some(g);
    }
    width
}

/// Draws `text` with top-left baseline derived from `(x, top_y)` in logical coordinates.
pub fn draw(canvas: &mut Canvas, face: Face, size: f32, x: f32, top_y: f32, color: Rgb, alpha: f32, text: &str) -> f32 {
    if text.is_empty() || alpha <= 0.002 {
        return 0.0;
    }
    let font = font_ref(face);
    let px_size = size * canvas.scale;
    let scaled = font.as_scaled(PxScale::from(px_size));
    let baseline_y = top_y * canvas.scale + scaled.ascent();
    let mut caret_x = x * canvas.scale;
    let start_x = caret_x;
    let mut prev = None;
    let clip = canvas.clip_bounds();

    for ch in text.chars() {
        let mapped = glyph_char(font, ch);
        let id = font.glyph_id(mapped);
        if let Some(p) = prev {
            caret_x += scaled.kern(p, id);
        }
        let glyph = id.with_scale_and_position(PxScale::from(px_size), ab_glyph::point(caret_x, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let bx = bounds.min.x.floor() as i32;
            let by = bounds.min.y.floor() as i32;
            outlined.draw(|gx, gy, cov| {
                let px = bx + gx as i32;
                let py = by + gy as i32;
                if px >= clip[0] && px < clip[2] && py >= clip[1] && py < clip[3] && cov > 0.01 {
                    canvas.blend_px(px, py, color, alpha * cov);
                }
            });
        }
        caret_x += scaled.h_advance(id);
        prev = Some(id);
    }
    (caret_x - start_x) / canvas.scale
}

/// Draws `text` clipped with `"..."` if wider than `max_width` logical pixels.
pub fn draw_elided(
    canvas: &mut Canvas,
    face: Face,
    size: f32,
    x: f32,
    top_y: f32,
    max_width: f32,
    color: Rgb,
    alpha: f32,
    text: &str,
) -> f32 {
    if measure(face, size, text) <= max_width {
        return draw(canvas, face, size, x, top_y, color, alpha, text);
    }
    let dots = "...";
    let dots_w = measure(face, size, dots);
    if max_width <= dots_w {
        return 0.0;
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if measure(face, size, &out) + dots_w > max_width {
            out.pop();
            break;
        }
    }
    out.push_str(dots);
    draw(canvas, face, size, x, top_y, color, alpha, &out)
}

/// Wraps `text` cleanly on word boundaries to fit `max_width` logical pixels.
pub fn wrap(face: Face, size: f32, text: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut current = String::new();
        for word in para.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
                continue;
            }
            let candidate = format!("{current} {word}");
            if measure(face, size, &candidate) <= max_width {
                current = candidate;
            } else {
                lines.push(current);
                current = word.to_owned();
            }
        }
        if !current.is_empty() || para.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}
