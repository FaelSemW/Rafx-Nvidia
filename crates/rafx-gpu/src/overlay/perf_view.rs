//! Proportional F9 performance HUD ("roxo dark fofo") with live frame-time graph,
//! VRAM pool breakdown, host allocations, and shader pipeline counters.

use super::canvas::Canvas;
use super::geometry::Rect;
use super::text::{self, Face};
use super::theme::{Rgb, Theme};
use super::widgets;

/// Named host or VRAM memory pool displayed inside F9 & F10.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pool {
    pub name: &'static str,
    pub bytes: u64,
    pub color: [u8; 3],
}

/// Graphics card memory figures and pool breakdown.
#[derive(Clone, Debug, PartialEq)]
pub struct Vram {
    pub used: u64,
    pub budget: u64,
    pub target: u64,
    pub over: bool,
    pub host_used: u64,
    pub host_budget: u64,
    pub pools: Vec<Pool>,
}

/// Bottleneck classification surfaced by the frame sampler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limiter {
    pub reason: &'static str,
    pub detail: String,
    pub critical: bool,
}

/// Display density of the F9 overlay corner panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerfSize {
    Simple,
    Stats,
    Detailed,
}

/// Complete snapshot rendered by F9 (`crate::overlay::perf`).
#[derive(Clone, Debug, PartialEq)]
pub struct PerfView {
    pub size: PerfSize,
    pub fps: Option<f32>,
    pub shown_fps: Option<f32>,
    pub frame_ms: Option<f32>,
    pub low_1pct_fps: Option<f32>,
    pub low_01pct_fps: Option<f32>,
    pub longest_ms: f32,
    pub median_ms: f32,
    pub frame_times: Vec<f32>,
    pub hitches: u32,
    pub gpu_busy: Option<f64>,
    pub copy_mb: f64,
    pub clock_line: Option<String>,
    pub ram_bytes: u64,
    pub vram: Option<Vram>,
    pub host_pools: Vec<Pool>,
    /// `[made, loaded, making, waiting]`
    pub pipelines: [u64; 4],
    pub limiter: Option<Limiter>,
}

pub fn format_bytes(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * MIB;
    if bytes >= 950 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / GIB)
    } else {
        format!("{:.0} MB", bytes as f64 / MIB)
    }
}

impl PerfView {
    pub fn draw(&self, theme: Theme, opacity_percent: u32, scale: f32) -> Canvas {
        let themed = theme.for_opacity(opacity_percent);
        let bg_alpha = Theme::backdrop_alpha(opacity_percent) as f32 / 255.0;
        if self.size == PerfSize::Simple {
            return self.draw_simple(themed, bg_alpha, scale);
        }

        let w = 286.0;
        let has_graph = !self.frame_times.is_empty();
        let has_vram = self.vram.is_some();
        let pool_summed: u64 = self.vram.as_ref().map_or(0, |v| v.pools.iter().map(|p| p.bytes).sum());
        let has_other_vram = self
            .vram
            .as_ref()
            .is_some_and(|v| v.used > pool_summed.saturating_add(8 << 20));
        let pool_rows = if self.size == PerfSize::Detailed {
            self.vram
                .as_ref()
                .map_or(0, |v| (v.pools.len() + usize::from(has_other_vram)).min(9))
        } else {
            0
        };
        let has_host_pools = self.size == PerfSize::Detailed && !self.host_pools.is_empty();
        let host_rows = if has_host_pools { self.host_pools.len().min(4) } else { 0 };
        let has_pipelines = self.pipelines.iter().any(|&v| v > 0);

        let mut h = 84.0; // header + FPS row
        if has_graph {
            h += 72.0;
        }
        if self.gpu_busy.is_some() || self.clock_line.is_some() || self.copy_mb > 0.05 {
            h += 24.0;
        }
        h += 24.0; // RAM
        if has_vram {
            h += 44.0;
            if pool_rows > 0 {
                h += 10.0 + pool_rows as f32 * 22.0;
            }
        }
        if host_rows > 0 {
            h += 22.0 + host_rows as f32 * 20.0;
        }
        if has_pipelines {
            h += 26.0;
        }
        if self.limiter.is_some() {
            h += 32.0;
        }
        h += 12.0;

        let mut canvas = Canvas::new(w, h, scale);
        let outer = Rect::new(1.0, 1.0, w - 2.0, h - 2.0);
        widgets::panel_chrome(&mut canvas, outer, 12.0, themed, bg_alpha, true);

        let mut y = 12.0;
        // Brand badge + RAFX title + GPU/status tag
        widgets::logo(&mut canvas, Rect::new(12.0, y, 22.0, 22.0), themed);
        text::draw(&mut canvas, Face::ItalicBlack, 13.5, 40.0, y + 3.0, themed.accent, 1.0, "RAFX");
        if let Some(low1) = self.low_1pct_fps {
            let tag = format!("1% {low1:.0}");
            let tw = text::measure(Face::SemiBold, 11.0, &tag);
            text::draw(&mut canvas, Face::SemiBold, 11.0, w - 14.0 - tw, y + 4.0, themed.muted, 1.0, &tag);
        }
        y += 30.0;

        // Hero FPS row
        let fps_str = self.fps.map_or_else(|| "--".to_owned(), |v| format!("{v:.0}"));
        let fw = text::draw(&mut canvas, Face::Heading, 24.0, 12.0, y - 3.0, themed.fg, 1.0, &fps_str);
        let mut cursor_x = 12.0 + fw + 5.0;
        if let Some(shown) = self.shown_fps {
            let shown_txt = format!("({shown:.0})");
            let sw = text::draw(&mut canvas, Face::Bold, 14.0, cursor_x, y + 5.0, themed.ok, 1.0, &shown_txt);
            cursor_x += sw + 5.0;
        }
        text::draw(&mut canvas, Face::SemiBold, 11.5, cursor_x, y + 7.5, themed.subtle, 1.0, "FPS");

        if let Some(ms) = self.frame_ms {
            let ms_txt = format!("{ms:.1} ms");
            let mw = text::measure(Face::Bold, 14.0, &ms_txt);
            text::draw(&mut canvas, Face::Bold, 14.0, w - 12.0 - mw, y + 4.0, themed.accent, 1.0, &ms_txt);
        }
        y += 34.0;

        // Frame-time sparkline graph
        if has_graph {
            let graph = Rect::new(12.0, y, w - 24.0, 56.0);
            self.draw_graph(&mut canvas, graph, themed);
            y += 66.0;
        }

        // GPU busy / copies / clock line
        if self.gpu_busy.is_some() || self.clock_line.is_some() || self.copy_mb > 0.05 {
            let label = match self.gpu_busy {
                Some(b) => format!("GPU {b:.0}%"),
                None => "GPU".to_owned(),
            };
            text::draw(&mut canvas, Face::SemiBold, 11.5, 12.0, y, themed.muted, 1.0, &label);
            let right = self
                .clock_line
                .clone()
                .unwrap_or_else(|| format!("copy {:.1} MB/f", self.copy_mb));
            let rw = text::measure(Face::Regular, 11.5, &right).min(170.0);
            text::draw_elided(&mut canvas, Face::Regular, 11.5, w - 12.0 - rw, y, 170.0, themed.fg, 1.0, &right);
            y += 22.0;
        }

        // RAM row
        text::draw(&mut canvas, Face::SemiBold, 11.5, 12.0, y, themed.muted, 1.0, "RAM");
        let ram_txt = format_bytes(self.ram_bytes);
        let rw = text::measure(Face::SemiBold, 11.5, &ram_txt);
        text::draw(&mut canvas, Face::SemiBold, 11.5, w - 12.0 - rw, y, themed.fg, 1.0, &ram_txt);
        y += 22.0;

        // VRAM section + bar
        if let Some(vram) = &self.vram {
            let v_col = if vram.over { themed.danger } else { themed.fg };
            text::draw(&mut canvas, Face::SemiBold, 11.5, 12.0, y, themed.muted, 1.0, "VRAM");
            let v_txt = format!("{} / {}", format_bytes(vram.used), format_bytes(vram.budget));
            let vw = text::measure(Face::SemiBold, 11.5, &v_txt);
            text::draw(&mut canvas, Face::SemiBold, 11.5, w - 12.0 - vw, y, v_col, 1.0, &v_txt);
            y += 18.0;

            draw_vram_meter(&mut canvas, Rect::new(12.0, y, w - 24.0, 8.0), vram, themed);
            y += 18.0;

            if pool_rows > 0 {
                let scale_max = vram.budget.max(vram.used).max(1) as f32;
                let direct_count = if has_other_vram && vram.pools.len() >= pool_rows {
                    pool_rows - 1
                } else {
                    vram.pools.len().min(pool_rows)
                };
                for pool in vram.pools.iter().take(direct_count) {
                    y = draw_vram_pool_row(&mut canvas, y, w, pool.name, pool.bytes, scale_max, Rgb(pool.color), themed);
                }
                if has_other_vram && direct_count < pool_rows {
                    let rem = vram.used.saturating_sub(pool_summed);
                    let c = if vram.over { themed.danger } else { themed.accent };
                    y = draw_vram_pool_row(&mut canvas, y, w, "other / driver", rem, scale_max, c, themed);
                }
            }
        }

        // Host pool breakdown (Detailed mode)
        if host_rows > 0 {
            y += 4.0;
            text::draw(&mut canvas, Face::Bold, 11.0, 12.0, y, themed.subtle, 1.0, "HOST POOLS");
            y += 16.0;
            for pool in self.host_pools.iter().take(host_rows) {
                let c = Rgb(pool.color);
                canvas.fill_circle(16.0, y + 6.0, 2.8, c, 1.0);
                text::draw_elided(&mut canvas, Face::Regular, 11.0, 24.0, y, 150.0, themed.muted, 1.0, pool.name);
                let p_txt = format_bytes(pool.bytes);
                let pw = text::measure(Face::SemiBold, 11.0, &p_txt);
                text::draw(&mut canvas, Face::SemiBold, 11.0, w - 12.0 - pw, y, themed.fg, 1.0, &p_txt);
                y += 18.0;
            }
        }

        // Pipelines counter row
        if has_pipelines {
            let [made, loaded, making, waiting] = self.pipelines;
            text::draw(&mut canvas, Face::SemiBold, 11.0, 12.0, y, themed.muted, 1.0, "Pipelines");
            let p_txt = if making > 0 || waiting > 0 {
                format!("{made} ok | {making} build | {waiting} wait")
            } else {
                format!("{made} ok ({loaded} cached)")
            };
            let pw = text::measure(Face::Regular, 11.0, &p_txt).min(186.0);
            let p_col = if waiting > 0 { themed.warn } else { themed.fg };
            text::draw_elided(&mut canvas, Face::Regular, 11.0, w - 12.0 - pw, y, 186.0, p_col, 1.0, &p_txt);
            y += 22.0;
        }

        // Limiter pill
        if let Some(lim) = &self.limiter {
            let pill = Rect::new(12.0, y, w - 24.0, 24.0);
            let col = if lim.critical { themed.danger } else { themed.warn };
            canvas.fill_rounded_rect(pill, 6.0, themed.surface, 0.95);
            canvas.stroke_rounded_rect(pill, 6.0, 1.0, col, 0.9);
            canvas.fill_circle(pill.x + 11.0, pill.y + 12.0, 3.0, col, 1.0);
            text::draw_elided(&mut canvas, Face::SemiBold, 11.0, pill.x + 20.0, pill.y + 5.0, pill.w - 28.0, col, 1.0, lim.reason);
        }

        canvas
    }

    fn draw_simple(&self, theme: Theme, bg_alpha: f32, scale: f32) -> Canvas {
        let fps = self.fps.map_or_else(|| "-- FPS".to_owned(), |v| format!("{v:.0} FPS"));
        let shown = self.shown_fps.map(|v| format!("({v:.0})"));
        let ms = self.frame_ms.map_or_else(|| "-- ms".to_owned(), |v| format!("{v:.1} ms"));
        let low = self.low_1pct_fps.map_or_else(|| "1% --".to_owned(), |v| format!("1% {v:.0}"));

        let mut total_w = 36.0 + text::measure(Face::Bold, 12.5, &fps) + 12.0;
        if let Some(ref s) = shown {
            total_w += text::measure(Face::Bold, 12.0, s) + 8.0;
        }
        total_w += text::measure(Face::SemiBold, 12.0, &ms) + 12.0;
        total_w += text::measure(Face::Regular, 11.5, &low) + 14.0;
        let h = 32.0;

        let mut canvas = Canvas::new(total_w, h, scale);
        widgets::panel_chrome(&mut canvas, Rect::new(1.0, 1.0, total_w - 2.0, h - 2.0), 9.0, theme, bg_alpha, false);
        canvas.draw_sparkle(16.0, 16.0, 5.2, theme.accent, 0.95);

        let mut x = 28.0;
        x += text::draw(&mut canvas, Face::Bold, 12.5, x, 9.0, theme.fg, 1.0, &fps) + 6.0;
        if let Some(ref s) = shown {
            x += text::draw(&mut canvas, Face::Bold, 12.0, x, 9.5, theme.ok, 1.0, s) + 8.0;
        } else {
            x += 4.0;
        }
        x += text::draw(&mut canvas, Face::SemiBold, 12.0, x, 9.5, theme.accent, 1.0, &ms) + 10.0;
        text::draw(&mut canvas, Face::Regular, 11.5, x, 10.0, theme.muted, 1.0, &low);
        canvas
    }

    fn draw_graph(&self, canvas: &mut Canvas, rect: Rect, theme: Theme) {
        widgets::draw_card(canvas, rect, 7.0, theme, 0.92);
        let top = self.longest_ms.max(1000.0 / 30.0);
        let hit_cut = (self.median_ms * 1.5).max(8.0);
        let count = self.frame_times.len();
        if count < 2 {
            return;
        }
        let prev_clip = canvas.push_clip(rect.inset(3.0, 3.0));
        let inner = rect.inset(4.0, 5.0);

        // Reference line at 16.6ms (60 FPS) when inside graph range
        if 16.67 < top {
            let gy = inner.bottom() - (16.67 / top) * inner.h;
            canvas.draw_line(inner.x, gy, inner.right(), gy, 0.8, theme.line_strong, 0.65);
        }

        let step = inner.w / (count - 1).max(1) as f32;
        for i in 1..count {
            let a = self.frame_times[i - 1];
            let b = self.frame_times[i];
            let x0 = inner.x + (i - 1) as f32 * step;
            let x1 = inner.x + i as f32 * step;
            let y0 = inner.bottom() - (a / top).clamp(0.0, 1.0) * inner.h;
            let y1 = inner.bottom() - (b / top).clamp(0.0, 1.0) * inner.h;
            let col = if b >= hit_cut && self.median_ms > 0.0 {
                theme.danger
            } else {
                theme.accent
            };
            canvas.draw_line(x0, y0, x1, y1, 1.6, col, 0.95);
        }
        canvas.pop_clip(prev_clip);
    }
}

pub fn draw_vram_meter(canvas: &mut Canvas, rect: Rect, vram: &Vram, theme: Theme) {
    canvas.fill_rounded_rect(rect, 3.5, theme.surface, 1.0);
    canvas.stroke_rounded_rect(rect, 3.5, 0.9, theme.line, 0.9);
    let scale_max = vram.budget.max(vram.used).max(1) as f32;

    let inner = rect.inset(1.0, 1.0);
    let prev = canvas.push_clip(inner);
    let mut x = inner.x;
    let mut summed = 0u64;
    for pool in &vram.pools {
        let w = (pool.bytes as f32 / scale_max) * inner.w;
        if w >= 1.0 {
            canvas.fill_rect(Rect::new(x, inner.y, w, inner.h), Rgb(pool.color), 0.95);
            x += w;
        }
        summed = summed.saturating_add(pool.bytes);
    }
    if vram.used > summed {
        let rem = ((vram.used - summed) as f32 / scale_max) * inner.w;
        if rem >= 1.0 {
            let rem_col = if vram.over { theme.danger } else { theme.accent };
            canvas.fill_rect(Rect::new(x, inner.y, rem.min(inner.right() - x), inner.h), rem_col, 0.85);
        }
    }
    canvas.pop_clip(prev);

    if vram.budget > 0 && vram.used > vram.budget {
        let mark_x = inner.x + ((vram.budget as f32 / scale_max) * inner.w).clamp(2.0, inner.w - 2.0);
        canvas.draw_line(mark_x, rect.y - 1.0, mark_x, rect.bottom() + 1.0, 1.4, theme.fg, 0.9);
    }
}

fn draw_vram_pool_row(
    canvas: &mut Canvas,
    y: f32,
    w: f32,
    name: &str,
    bytes: u64,
    scale_max: f32,
    color: Rgb,
    themed: Theme,
) -> f32 {
    canvas.fill_circle(16.0, y + 6.5, 3.0, color, 1.0);
    text::draw_elided(canvas, Face::Regular, 11.0, 24.0, y, 150.0, themed.muted, 1.0, name);
    let p_txt = format_bytes(bytes);
    let pw = text::measure(Face::SemiBold, 11.0, &p_txt);
    text::draw(canvas, Face::SemiBold, 11.0, w - 12.0 - pw, y, themed.fg, 1.0, &p_txt);
    let bar = Rect::new(24.0, y + 15.0, w - 36.0, 2.5);
    canvas.fill_rounded_rect(bar, 1.0, themed.surface, 0.85);
    let frac = (bytes as f32 / scale_max).clamp(0.02, 1.0);
    canvas.fill_rounded_rect(Rect::new(bar.x, bar.y, bar.w * frac, bar.h), 1.0, color, 0.95);
    y + 22.0
}
