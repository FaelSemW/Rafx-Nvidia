//! Proportional F10 Settings overlay ("roxo dark fofo"): tabbed list, mouse
//! hit-testing boxes, VRAM sidebar, inspector panel, and key legend footer.

use super::canvas::Canvas;
use super::geometry::{Point, Rect, Target};
use super::perf_view::{Vram, draw_vram_meter, format_bytes};
use super::text::{self, Face};
use super::theme::Theme;
use super::widgets;

pub const MENU_W: f32 = 900.0;
pub const MENU_H: f32 = 540.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub text: String,
    pub problem: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Switch(bool),
    Slider { value: String, fraction: f32 },
    Stepper { value: String, index: usize, count: usize },
    Key { text: String, listening: bool },
    Button(String),
    Fixed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Heading {
        title: String,
        note: Option<String>,
        major: bool,
    },
    Option {
        label: String,
        control: Control,
        changed: bool,
        disabled: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inspector {
    pub title: String,
    pub about: String,
    pub current: String,
    pub default_value: String,
    pub can_reset: bool,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyHint {
    pub keys: Vec<String>,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsView {
    pub tabs: Vec<String>,
    pub active_tab: usize,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub hovered: Option<Target>,
    pub active_drag: Option<usize>,
    pub scroll: f32,
    pub vram: Option<Vram>,
    pub inspector: Option<Inspector>,
    pub status: Option<Status>,
    pub hints: Vec<KeyHint>,
    pub version_label: String,
    pub opacity_percent: u32,
}

#[derive(Clone, Copy, Debug)]
struct RowHit {
    row: Rect,
    control: Option<ControlHit>,
}

#[derive(Clone, Copy, Debug)]
enum ControlHit {
    Switch(Rect),
    Stepper { all: Rect, prev: Rect, next: Rect },
    Slider { track: Rect },
    Press(Rect),
}

struct Layout {
    tab_rects: Vec<Rect>,
    close_btn: Rect,
    list_rect: Rect,
    scrollbar_track: Option<Rect>,
    scrollbar_thumb: Option<Rect>,
    scroll_most: f32,
    row_tops: Vec<(f32, f32)>,
    row_hits: Vec<RowHit>,
    vram_card: Option<Rect>,
    inspector_card: Rect,
    reset_btn: Option<Rect>,
}

impl SettingsView {
    pub fn scroll_most(&self) -> f32 {
        self.layout().scroll_most
    }

    pub fn entry_bounds(&self, idx: usize) -> Option<(f32, f32, f32)> {
        let lay = self.layout();
        lay.row_tops
            .get(idx)
            .map(|&(y, h)| (y - lay.list_rect.y, h, lay.list_rect.h))
    }

    pub fn target(&self, p: Point) -> Option<Target> {
        let lay = self.layout();
        if lay.close_btn.contains(p) {
            return Some(Target::Close);
        }
        for (i, &rect) in lay.tab_rects.iter().enumerate() {
            if rect.contains(p) {
                return Some(Target::Tab(i));
            }
        }
        if let Some(track) = lay.scrollbar_track {
            let wide = Rect::new(track.x - 4.0, track.y, track.w + 8.0, track.h);
            if wide.contains(p) {
                return Some(Target::Scrollbar(self.scroll_for_track_y(p.y, &lay)));
            }
        }
        if let Some(btn) = lay.reset_btn
            && btn.contains(p)
        {
            return Some(Target::Reset);
        }
        if lay.list_rect.contains(p) {
            for (i, hit) in lay.row_hits.iter().enumerate() {
                if !hit.row.contains(p) {
                    continue;
                }
                if let Some(ctrl) = hit.control {
                    match ctrl {
                        ControlHit::Switch(r) if r.contains(p) => return Some(Target::Switch(i)),
                        ControlHit::Stepper { prev, next, .. } => {
                            if prev.contains(p) {
                                return Some(Target::Previous(i));
                            }
                            if next.contains(p) {
                                return Some(Target::Next(i));
                            }
                        }
                        ControlHit::Slider { track } if track.contains(p) => {
                            let f = ((p.x - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                            return Some(Target::Slider(i, f));
                        }
                        ControlHit::Press(r) if r.contains(p) => return Some(Target::Press(i)),
                        _ => {}
                    }
                }
                if matches!(self.entries.get(i), Some(Entry::Option { .. })) {
                    return Some(Target::Row(i));
                }
            }
        }
        None
    }

    pub fn scroll_at(&self, p: Point) -> f32 {
        let lay = self.layout();
        self.scroll_for_track_y(p.y, &lay)
    }

    pub fn slider_fraction(&self, selected: Option<usize>, p: Point) -> f32 {
        let lay = self.layout();
        let Some(idx) = selected else {
            return 0.0;
        };
        let Some(hit) = lay.row_hits.get(idx) else {
            return 0.0;
        };
        if let Some(ControlHit::Slider { track }) = hit.control {
            return ((p.x - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
        }
        0.0
    }

    fn scroll_for_track_y(&self, py: f32, lay: &Layout) -> f32 {
        let Some(track) = lay.scrollbar_track else {
            return 0.0;
        };
        let thumb_h = lay.scrollbar_thumb.map_or(24.0, |t| t.h);
        let span = (track.h - thumb_h).max(1.0);
        let frac = ((py - track.y - thumb_h * 0.5) / span).clamp(0.0, 1.0);
        frac * lay.scroll_most
    }

    fn layout(&self) -> Layout {
        let mut tab_rects = Vec::with_capacity(self.tabs.len());
        let mut tx = 136.0;
        for tab in &self.tabs {
            let tw = text::measure(Face::SemiBold, 13.0, tab) + 22.0;
            tab_rects.push(Rect::new(tx, 16.0, tw, 30.0));
            tx += tw + 6.0;
        }
        let close_btn = Rect::new(MENU_W - 44.0, 17.0, 28.0, 28.0);

        let list_rect = Rect::new(16.0, 62.0, 554.0, 424.0);
        let mut cursor_y = list_rect.y + 4.0;
        let mut row_tops = Vec::with_capacity(self.entries.len());
        for (idx, entry) in self.entries.iter().enumerate() {
            let h = match entry {
                Entry::Heading { note, major, .. } => {
                    if *major {
                        let lines = note
                            .as_deref()
                            .map_or(1, |n| text::wrap(Face::Regular, 11.5, n, list_rect.w - 32.0).len());
                        28.0 + lines as f32 * 16.0 + 12.0
                    } else if idx == 0 {
                        26.0
                    } else {
                        34.0
                    }
                }
                Entry::Option { .. } => 40.0,
            };
            row_tops.push((cursor_y, h));
            cursor_y += h + 4.0;
        }
        let total_h = (cursor_y - list_rect.y).max(0.0);
        let scroll_most = (total_h - list_rect.h).max(0.0);
        let clamped_scroll = self.scroll.clamp(0.0, scroll_most);

        let mut row_hits = Vec::with_capacity(self.entries.len());
        for (i, entry) in self.entries.iter().enumerate() {
            let (base_y, h) = row_tops[i];
            let row = Rect::new(list_rect.x + 2.0, base_y - clamped_scroll, list_rect.w - 4.0, h);
            let control = match entry {
                Entry::Heading { .. } => None,
                Entry::Option { control, .. } => {
                    let cy = row.y + (row.h - 28.0) * 0.5;
                    let right = row.right() - 10.0;
                    Some(match control {
                        Control::Switch(_) => ControlHit::Switch(Rect::new(right - 44.0, cy, 44.0, 28.0)),
                        Control::Slider { .. } => ControlHit::Slider {
                            track: Rect::new(right - 140.0, cy, 140.0, 28.0),
                        },
                        Control::Stepper { .. } => {
                            let all = Rect::new(right - 190.0, cy, 190.0, 28.0);
                            ControlHit::Stepper {
                                all,
                                prev: Rect::new(all.x, all.y, 26.0, all.h),
                                next: Rect::new(all.right() - 26.0, all.y, 26.0, all.h),
                            }
                        }
                        Control::Key { .. } | Control::Button(_) | Control::Fixed(_) => {
                            ControlHit::Press(Rect::new(right - 160.0, cy, 160.0, 28.0))
                        }
                    })
                }
            };
            row_hits.push(RowHit { row, control });
        }

        let (scrollbar_track, scrollbar_thumb) = if scroll_most > 0.5 {
            let track = Rect::new(list_rect.right() + 5.0, list_rect.y + 4.0, 6.0, list_rect.h - 8.0);
            let ratio = (list_rect.h / total_h.max(1.0)).clamp(0.12, 1.0);
            let thumb_h = (track.h * ratio).max(24.0);
            let thumb_y = track.y + (track.h - thumb_h) * (clamped_scroll / scroll_most);
            (Some(track), Some(Rect::new(track.x, thumb_y, track.w, thumb_h)))
        } else {
            (None, None)
        };

        let side_x = 588.0;
        let side_w = MENU_W - side_x - 16.0;
        let (vram_card, ins_y) = if let Some(vram) = &self.vram {
            let h = vram_card_height(vram);
            (Some(Rect::new(side_x, 62.0, side_w, h)), 62.0 + h + 10.0)
        } else {
            (None, 62.0)
        };
        let inspector_card = Rect::new(side_x, ins_y, side_w, 486.0 - ins_y);
        let reset_btn = self.inspector.as_ref().filter(|i| i.can_reset).map(|_| {
            Rect::new(
                inspector_card.x + 14.0,
                inspector_card.bottom() - 42.0,
                inspector_card.w - 28.0,
                30.0,
            )
        });

        Layout {
            tab_rects,
            close_btn,
            list_rect,
            scrollbar_track,
            scrollbar_thumb,
            scroll_most,
            row_tops,
            row_hits,
            vram_card,
            inspector_card,
            reset_btn,
        }
    }

    pub fn draw(&self, theme: Theme, scale: f32) -> Canvas {
        let themed = theme.for_opacity(self.opacity_percent);
        let bg_alpha = Theme::backdrop_alpha(self.opacity_percent) as f32 / 255.0;
        let lay = self.layout();

        let mut canvas = Canvas::new(MENU_W, MENU_H, scale);
        widgets::panel_chrome(
            &mut canvas,
            Rect::new(1.0, 1.0, MENU_W - 2.0, MENU_H - 2.0),
            14.0,
            themed,
            bg_alpha,
            false,
        );

        // Header: Kuromi mark + wordmark + tabs + close button
        widgets::logo(&mut canvas, Rect::new(16.0, 16.0, 30.0, 30.0), themed);
        text::draw(&mut canvas, Face::ItalicBlack, 18.0, 54.0, 19.5, themed.fg, 1.0, "RAFX");

        for (i, (label, &rect)) in self.tabs.iter().zip(&lay.tab_rects).enumerate() {
            let active = i == self.active_tab;
            let hov = self.hovered == Some(Target::Tab(i));
            if active {
                canvas.fill_rounded_rect(rect, 8.0, themed.surface, 1.0);
                canvas.stroke_rounded_rect(rect, 8.0, 1.0, themed.accent, 0.85);
            } else if hov {
                canvas.fill_rounded_rect(rect, 8.0, themed.hover, 0.9);
            }
            let tw = text::measure(Face::SemiBold, 13.0, label);
            text::draw(
                &mut canvas,
                Face::SemiBold,
                13.0,
                rect.x + (rect.w - tw) * 0.5,
                rect.y + 7.5,
                if active { themed.accent } else if hov { themed.fg } else { themed.muted },
                1.0,
                label,
            );
        }

        // Close button (X)
        let close_hov = self.hovered == Some(Target::Close);
        canvas.fill_rounded_rect(
            lay.close_btn,
            7.0,
            if close_hov { themed.hover } else { themed.surface },
            0.95,
        );
        canvas.stroke_rounded_rect(
            lay.close_btn,
            7.0,
            1.0,
            if close_hov { themed.accent } else { themed.line },
            0.9,
        );
        let xw = text::measure(Face::Bold, 12.5, "X");
        text::draw(
            &mut canvas,
            Face::Bold,
            12.5,
            lay.close_btn.x + (lay.close_btn.w - xw) * 0.5,
            lay.close_btn.y + 6.5,
            if close_hov { themed.accent } else { themed.muted },
            1.0,
            "X",
        );

        canvas.draw_line(16.0, 54.0, MENU_W - 16.0, 54.0, 1.0, themed.line, 0.85);

        // Left list pane card
        widgets::draw_card(&mut canvas, lay.list_rect, 10.0, themed, bg_alpha * 0.95);
        let prev_clip = canvas.push_clip(lay.list_rect.inset(2.0, 2.0));

        for (i, (entry, hit)) in self.entries.iter().zip(&lay.row_hits).enumerate() {
            if hit.row.bottom() < lay.list_rect.y || hit.row.y > lay.list_rect.bottom() {
                continue;
            }
            match entry {
                Entry::Heading { title, note, major } => {
                    if *major {
                        let box_r = hit.row.inset(6.0, 2.0);
                        canvas.fill_rounded_rect(box_r, 8.0, themed.surface, 0.95);
                        canvas.stroke_rounded_rect(box_r, 8.0, 1.0, themed.warn, 0.75);
                        canvas.fill_circle(box_r.x + 14.0, box_r.y + 16.0, 3.5, themed.warn, 1.0);
                        text::draw(&mut canvas, Face::Bold, 13.0, box_r.x + 24.0, box_r.y + 8.5, themed.warn, 1.0, title);
                        if let Some(n) = note {
                            let lines = text::wrap(Face::Regular, 11.5, n, box_r.w - 24.0);
                            for (li, line) in lines.iter().enumerate() {
                                text::draw(
                                    &mut canvas,
                                    Face::Regular,
                                    11.5,
                                    box_r.x + 12.0,
                                    box_r.y + 28.0 + li as f32 * 16.0,
                                    themed.muted,
                                    1.0,
                                    line,
                                );
                            }
                        }
                    } else {
                        let ty = hit.row.bottom() - 22.0;
                        text::draw(&mut canvas, Face::Bold, 11.5, hit.row.x + 10.0, ty, themed.accent, 1.0, title);
                        let tw = text::measure(Face::Bold, 11.5, title);
                        canvas.draw_line(
                            hit.row.x + 18.0 + tw,
                            ty + 7.5,
                            hit.row.right() - 10.0,
                            ty + 7.5,
                            1.0,
                            themed.line,
                            0.8,
                        );
                    }
                }
                Entry::Option { label, control, changed, disabled } => {
                    let selected = self.selected == Some(i);
                    let row_hov = matches!(
                        self.hovered,
                        Some(
                            Target::Row(idx)
                                | Target::Previous(idx)
                                | Target::Next(idx)
                                | Target::Switch(idx)
                                | Target::Press(idx)
                                | Target::Slider(idx, _)
                        ) if idx == i
                    );
                    if selected {
                        canvas.fill_rounded_rect(hit.row, 8.0, themed.surface, 1.0);
                        canvas.stroke_rounded_rect(hit.row, 8.0, 1.1, themed.accent, 0.85);
                        canvas.fill_rounded_rect(
                            Rect::new(hit.row.x + 3.0, hit.row.y + 8.0, 3.0, hit.row.h - 16.0),
                            1.5,
                            themed.accent,
                            1.0,
                        );
                    } else if row_hov {
                        canvas.fill_rounded_rect(hit.row, 8.0, themed.hover, 0.9);
                    }

                    if *changed {
                        canvas.fill_circle(hit.row.x + 13.0, hit.row.y + hit.row.h * 0.5, 2.8, themed.accent, 1.0);
                    }

                    let label_x = hit.row.x + 22.0;
                    let ctrl_left = match hit.control {
                        Some(ControlHit::Switch(r)) => r.x - 12.0,
                        Some(ControlHit::Stepper { all, .. }) => all.x - 12.0,
                        Some(ControlHit::Slider { track }) => track.x - 76.0,
                        Some(ControlHit::Press(r)) => r.x - 12.0,
                        None => hit.row.right() - 12.0,
                    };
                    let label_w = (ctrl_left - label_x).max(60.0);
                    let text_col = if *disabled {
                        themed.subtle
                    } else if selected {
                        themed.fg
                    } else {
                        themed.fg.mix(themed.muted, 0.2)
                    };
                    text::draw_elided(
                        &mut canvas,
                        if selected { Face::SemiBold } else { Face::Regular },
                        13.0,
                        label_x,
                        hit.row.y + (hit.row.h - 16.0) * 0.5,
                        label_w,
                        text_col,
                        1.0,
                        label,
                    );

                    match (control, hit.control) {
                        (Control::Switch(on), Some(ControlHit::Switch(r))) => {
                            let hov = self.hovered == Some(Target::Switch(i));
                            widgets::draw_switch(&mut canvas, r, *on, hov, *disabled, themed);
                        }
                        (Control::Slider { value, fraction }, Some(ControlHit::Slider { track })) => {
                            let hov = matches!(self.hovered, Some(Target::Slider(idx, _)) if idx == i);
                            let act = self.active_drag == Some(i);
                            widgets::draw_slider(&mut canvas, track, *fraction, value, hov, act, *disabled, themed);
                        }
                        (Control::Stepper { value, index, count }, Some(ControlHit::Stepper { all, .. })) => {
                            let hp = self.hovered == Some(Target::Previous(i));
                            let hn = self.hovered == Some(Target::Next(i));
                            widgets::draw_stepper(&mut canvas, all, value, *index, *count, hp, hn, *disabled, themed);
                        }
                        (Control::Key { text: ktxt, listening }, Some(ControlHit::Press(r))) => {
                            let hov = self.hovered == Some(Target::Press(i));
                            widgets::draw_action_pill(&mut canvas, r, ktxt, *listening, hov, *disabled, themed);
                        }
                        (Control::Button(btxt), Some(ControlHit::Press(r))) => {
                            let hov = self.hovered == Some(Target::Press(i));
                            widgets::draw_action_pill(&mut canvas, r, btxt, false, hov, *disabled, themed);
                        }
                        (Control::Fixed(ftxt), Some(ControlHit::Press(r))) => {
                            let fw = text::measure(Face::SemiBold, 12.5, ftxt).min(r.w);
                            text::draw_elided(
                                &mut canvas,
                                Face::SemiBold,
                                12.5,
                                r.right() - fw,
                                r.y + (r.h - 15.0) * 0.5,
                                r.w,
                                themed.muted,
                                1.0,
                                ftxt,
                            );
                        }
                        _ => {}
                    }
                }
            }
        }
        canvas.pop_clip(prev_clip);

        // Scrollbar
        if let (Some(track), Some(thumb)) = (lay.scrollbar_track, lay.scrollbar_thumb) {
            canvas.fill_rounded_rect(track, 3.0, themed.surface, 0.85);
            let hov = matches!(self.hovered, Some(Target::Scrollbar(_)));
            canvas.fill_rounded_rect(thumb, 3.0, if hov { themed.accent } else { themed.line_strong }, 1.0);
        }

        // Right Sidebar: VRAM card
        if let (Some(vram), Some(card)) = (&self.vram, lay.vram_card) {
            widgets::draw_card(&mut canvas, card, 10.0, themed, bg_alpha * 0.95);
            text::draw(&mut canvas, Face::Bold, 11.5, card.x + 14.0, card.y + 11.0, themed.muted, 1.0, "VRAM");
            let vtxt = format!("{} / {}", format_bytes(vram.used), format_bytes(vram.budget));
            let vw = text::measure(Face::Bold, 12.0, &vtxt);
            text::draw(
                &mut canvas,
                Face::Bold,
                12.0,
                card.right() - 14.0 - vw,
                card.y + 10.5,
                if vram.over { themed.danger } else { themed.fg },
                1.0,
                &vtxt,
            );
            draw_vram_meter(&mut canvas, Rect::new(card.x + 14.0, card.y + 32.0, card.w - 28.0, 9.0), vram, themed);

            let items = vram_legend_items(vram, themed);
            let inner_w = card.w - 28.0;
            let col_gap = 10.0;
            let col_w = (inner_w - col_gap) * 0.5;
            let rows = items.len().min(8).div_ceil(2);
            let grid_y = card.y + 49.0;
            for (idx, (name, val, col)) in items.iter().take(8).enumerate() {
                let row_idx = idx / 2;
                let col_idx = idx % 2;
                let cx = card.x + 14.0 + col_idx as f32 * (col_w + col_gap);
                let cy = grid_y + row_idx as f32 * 14.5;
                canvas.fill_circle(cx + 3.0, cy + 5.5, 2.8, *col, 1.0);
                let vw_item = text::measure(Face::SemiBold, 9.6, val);
                text::draw(&mut canvas, Face::SemiBold, 9.6, cx + col_w - vw_item, cy, themed.fg, 1.0, val);
                let name_max = (col_w - vw_item - 13.0).max(24.0);
                text::draw_elided(&mut canvas, Face::Regular, 9.6, cx + 9.0, cy, name_max, themed.muted, 1.0, name);
            }
            let footer_y = grid_y + rows as f32 * 14.5 + 3.0;
            if vram.over {
                text::draw(&mut canvas, Face::SemiBold, 10.2, card.x + 14.0, footer_y, themed.danger, 1.0, "VRAM over budget - lower texture detail");
            } else if vram.budget > 0 {
                let note = format!("| Budget marker: {}", format_bytes(vram.budget));
                text::draw(&mut canvas, Face::Regular, 10.0, card.x + 14.0, footer_y, themed.subtle, 1.0, &note);
            }
        }

        // Right Sidebar: Inspector card
        widgets::draw_card(&mut canvas, lay.inspector_card, 10.0, themed, bg_alpha * 0.95);
        if let Some(ins) = &self.inspector {
            let ix = lay.inspector_card.x + 14.0;
            let iw = lay.inspector_card.w - 28.0;
            let mut iy = lay.inspector_card.y + 14.0;

            canvas.draw_sparkle(ix + 5.0, iy + 8.0, 4.5, themed.accent, 0.9);
            let title_lines = text::wrap(Face::Bold, 14.5, &ins.title, iw - 16.0);
            for line in title_lines.iter().take(2) {
                text::draw(&mut canvas, Face::Bold, 14.5, ix + 15.0, iy, themed.fg, 1.0, line);
                iy += 20.0;
            }
            iy += 6.0;

            let about_lines = text::wrap(Face::Regular, 12.0, &ins.about, iw);
            for line in about_lines.iter().take(6) {
                text::draw(&mut canvas, Face::Regular, 12.0, ix, iy, themed.muted, 1.0, line);
                iy += 17.5;
            }
            iy += 8.0;

            if !ins.current.is_empty() || !ins.default_value.is_empty() {
                canvas.draw_line(ix, iy, ix + iw, iy, 1.0, themed.line, 0.7);
                iy += 10.0;
                if !ins.current.is_empty() {
                    text::draw(&mut canvas, Face::SemiBold, 11.5, ix, iy, themed.subtle, 1.0, "Current");
                    let cw = text::measure(Face::SemiBold, 11.5, &ins.current).min(iw - 65.0);
                    text::draw_elided(&mut canvas, Face::SemiBold, 11.5, ix + iw - cw, iy, iw - 65.0, themed.fg, 1.0, &ins.current);
                    iy += 18.0;
                }
                if !ins.default_value.is_empty() {
                    text::draw(&mut canvas, Face::SemiBold, 11.5, ix, iy, themed.subtle, 1.0, "Default");
                    let dw = text::measure(Face::Regular, 11.5, &ins.default_value).min(iw - 65.0);
                    text::draw_elided(&mut canvas, Face::Regular, 11.5, ix + iw - dw, iy, iw - 65.0, themed.muted, 1.0, &ins.default_value);
                    iy += 18.0;
                }
            }

            let msg = self
                .status
                .as_ref()
                .map(|s| (s.text.as_str(), s.problem))
                .or_else(|| ins.note.as_deref().map(|n| (n, false)));
            if let Some((text_msg, is_prob)) = msg {
                let col = if is_prob { themed.danger } else { themed.ok };
                let note_lines = text::wrap(Face::Regular, 11.2, text_msg, iw - 18.0);
                let box_h = (note_lines.len().min(3) as f32) * 15.5 + 12.0;
                let max_top = lay.reset_btn.map_or(lay.inspector_card.bottom() - 12.0, |b| b.y - 8.0) - box_h;
                let ny = iy.max(max_top - 4.0).min(max_top);
                if ny >= iy - 2.0 {
                    let nr = Rect::new(ix, ny, iw, box_h);
                    canvas.fill_rounded_rect(nr, 7.0, themed.surface, 0.95);
                    canvas.stroke_rounded_rect(nr, 7.0, 1.0, col, 0.7);
                    for (li, l) in note_lines.iter().take(3).enumerate() {
                        text::draw(&mut canvas, Face::Regular, 11.2, ix + 9.0, ny + 6.0 + li as f32 * 15.5, col, 1.0, l);
                    }
                }
            }

            if let Some(btn) = lay.reset_btn {
                let hov = self.hovered == Some(Target::Reset);
                widgets::draw_action_pill(&mut canvas, btn, "Reset to default", false, hov, false, themed);
            }
        }

        // Footer bar with keycap legends and version badge
        let fy = MENU_H - 36.0;
        let mut hx = 18.0;
        for hint in &self.hints {
            let key_refs: Vec<&str> = hint.keys.iter().map(String::as_str).collect();
            hx += widgets::draw_key_hint(&mut canvas, hx, fy, &key_refs, &hint.label, themed) + 14.0;
        }
        let vw = text::measure(Face::SemiBold, 11.5, &self.version_label);
        text::draw(&mut canvas, Face::SemiBold, 11.5, MENU_W - 18.0 - vw, fy + 3.0, themed.subtle, 1.0, &self.version_label);

        canvas
    }
}

fn vram_has_remainder(vram: &Vram) -> Option<u64> {
    let summed: u64 = vram.pools.iter().map(|p| p.bytes).sum();
    (vram.used > summed.saturating_add(8 << 20)).then(|| vram.used - summed)
}

fn vram_card_height(vram: &Vram) -> f32 {
    let count = (vram.pools.len() + usize::from(vram_has_remainder(vram).is_some())).min(8);
    let rows = count.div_ceil(2) as f32;
    let footer_h = if vram.over || vram.budget > 0 { 20.0 } else { 8.0 };
    (52.0 + rows * 14.5 + footer_h).max(96.0)
}

fn vram_legend_items(vram: &Vram, theme: Theme) -> Vec<(&'static str, String, super::theme::Rgb)> {
    let mut items: Vec<(&'static str, String, super::theme::Rgb)> = vram
        .pools
        .iter()
        .map(|p| (p.name, format_bytes(p.bytes), super::theme::Rgb(p.color)))
        .collect();
    if let Some(rem) = vram_has_remainder(vram) {
        let col = if vram.over { theme.danger } else { theme.accent };
        items.push(("other / driver", format_bytes(rem), col));
    }
    items
}
