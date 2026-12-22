//! CPU premultiplied-alpha sRGB pixel canvas with anti-aliased SDF rounded rects,
//! circles, thick lines, and star/emblem polygons.

use std::sync::OnceLock;

use super::geometry::Rect;
use super::theme::Rgb;

/// Lookup tables converting 8-bit sRGB <-> linear float (`0.0..=1.0`).
struct Lut {
    to_linear: [f32; 256],
    to_srgb: [u8; 4096],
}

fn lut() -> &'static Lut {
    static LUT: OnceLock<Lut> = OnceLock::new();
    LUT.get_or_init(|| {
        let to_linear = std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        let to_srgb = std::array::from_fn(|i| {
            let l = i as f32 / 4095.0;
            let s = if l <= 0.003_130_8 {
                l * 12.92
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            (s * 255.0).round().clamp(0.0, 255.0) as u8
        });
        Lut { to_linear, to_srgb }
    })
}

#[inline]
fn linear_to_u8(v: f32) -> u8 {
    let idx = (v.clamp(0.0, 1.0) * 4095.0).round() as usize;
    lut().to_srgb[idx.min(4095)]
}

/// Premultiplied RGBA8 raster target in sRGB space (`DXGI_FORMAT_R8G8B8A8_UNORM`).
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    /// Premultiplied `[R, G, B, A]` pixels.
    pub data: Vec<u8>,
    clip: [i32; 4],
}

impl Canvas {
    pub fn new(logical_w: f32, logical_h: f32, scale: f32) -> Self {
        let scale = scale.clamp(0.5, 4.0);
        let width = (logical_w * scale).ceil().max(1.0) as u32;
        let height = (logical_h * scale).ceil().max(1.0) as u32;
        Self {
            width,
            height,
            scale,
            data: vec![0; (width * height * 4) as usize],
            clip: [0, 0, width as i32, height as i32],
        }
    }

    pub fn push_clip(&mut self, rect: Rect) -> [i32; 4] {
        let prev = self.clip;
        let x0 = (rect.x * self.scale).floor() as i32;
        let y0 = (rect.y * self.scale).floor() as i32;
        let x1 = (rect.right() * self.scale).ceil() as i32;
        let y1 = (rect.bottom() * self.scale).ceil() as i32;
        self.clip = [
            prev[0].max(x0).clamp(0, self.width as i32),
            prev[1].max(y0).clamp(0, self.height as i32),
            prev[2].min(x1).clamp(0, self.width as i32),
            prev[3].min(y1).clamp(0, self.height as i32),
        ];
        prev
    }

    pub fn pop_clip(&mut self, prev: [i32; 4]) {
        self.clip = prev;
    }

    #[inline]
    pub fn clip_bounds(&self) -> [i32; 4] {
        self.clip
    }

    /// Blends non-premultiplied sRGB `color` with coverage `alpha` (`0.0..=1.0`)
    /// onto pixel `(x, y)` using source-over in linear light, storing premultiplied sRGB.
    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, color: Rgb, alpha: f32) {
        if alpha <= 0.002
            || x < self.clip[0]
            || x >= self.clip[2]
            || y < self.clip[1]
            || y >= self.clip[3]
        {
            return;
        }
        let a = alpha.clamp(0.0, 1.0);
        let idx = ((y as u32 * self.width + x as u32) * 4) as usize;
        let lut = lut();

        let da = f32::from(self.data[idx + 3]) / 255.0;
        let inv_a = 1.0 - a;
        let out_a = a + da * inv_a;
        if out_a <= 0.001 {
            return;
        }

        // Convert stored premul sRGB -> straight linear for clean gamma-correct AA.
        let sr = lut.to_linear[self.data[idx] as usize];
        let sg = lut.to_linear[self.data[idx + 1] as usize];
        let sb = lut.to_linear[self.data[idx + 2] as usize];
        let lr = lut.to_linear[color.0[0] as usize];
        let lg = lut.to_linear[color.0[1] as usize];
        let lb = lut.to_linear[color.0[2] as usize];

        let mix_channel = |fg_lin: f32, dst_premul_srgb_lin: f32| -> u8 {
            let straight = (fg_lin * a + dst_premul_srgb_lin * inv_a) / out_a;
            let srgb = f32::from(linear_to_u8(straight)) / 255.0;
            (srgb * out_a * 255.0).round().clamp(0.0, 255.0) as u8
        };

        // Fast exact path when destination is nearly opaque (~bg behind cards) or fully transparent.
        if da <= 0.002 {
            self.data[idx] = (f32::from(color.0[0]) * a).round().clamp(0.0, 255.0) as u8;
            self.data[idx + 1] = (f32::from(color.0[1]) * a).round().clamp(0.0, 255.0) as u8;
            self.data[idx + 2] = (f32::from(color.0[2]) * a).round().clamp(0.0, 255.0) as u8;
            self.data[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            return;
        }
        self.data[idx] = mix_channel(lr, sr);
        self.data[idx + 1] = mix_channel(lg, sg);
        self.data[idx + 2] = mix_channel(lb, sb);
        self.data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Rgb, alpha: f32) {
        let x0 = ((rect.x * self.scale).floor() as i32).max(self.clip[0]);
        let y0 = ((rect.y * self.scale).floor() as i32).max(self.clip[1]);
        let x1 = ((rect.right() * self.scale).ceil() as i32).min(self.clip[2]);
        let y1 = ((rect.bottom() * self.scale).ceil() as i32).min(self.clip[3]);
        let rx0 = rect.x * self.scale;
        let ry0 = rect.y * self.scale;
        let rx1 = rect.right() * self.scale;
        let ry1 = rect.bottom() * self.scale;

        for y in y0..y1 {
            let cy = ((y as f32 + 1.0).min(ry1) - (y as f32).max(ry0)).clamp(0.0, 1.0);
            for x in x0..x1 {
                let cx = ((x as f32 + 1.0).min(rx1) - (x as f32).max(rx0)).clamp(0.0, 1.0);
                self.blend_px(x, y, color, alpha * cx * cy);
            }
        }
    }

    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, color: Rgb, alpha: f32) {
        if rect.w <= 0.0 || rect.h <= 0.0 || alpha <= 0.002 {
            return;
        }
        let s = self.scale;
        let rx0 = rect.x * s;
        let ry0 = rect.y * s;
        let rw = rect.w * s;
        let rh = rect.h * s;
        let r = (radius * s).min(rw * 0.5).min(rh * 0.5).max(0.0);
        let hw = rw * 0.5;
        let hh = rh * 0.5;
        let cx = rx0 + hw;
        let cy = ry0 + hh;

        let x0 = ((rx0 - 1.0).floor() as i32).max(self.clip[0]);
        let y0 = ((ry0 - 1.0).floor() as i32).max(self.clip[1]);
        let x1 = ((rx0 + rw + 1.0).ceil() as i32).min(self.clip[2]);
        let y1 = ((ry0 + rh + 1.0).ceil() as i32).min(self.clip[3]);

        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            let qy = py.abs() - (hh - r);
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let qx = px.abs() - (hw - r);
                let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(x, y, color, alpha * cov);
                }
            }
        }
    }

    pub fn stroke_rounded_rect(
        &mut self,
        rect: Rect,
        radius: f32,
        thickness: f32,
        color: Rgb,
        alpha: f32,
    ) {
        if rect.w <= 0.0 || rect.h <= 0.0 || alpha <= 0.002 {
            return;
        }
        let s = self.scale;
        let rx0 = rect.x * s;
        let ry0 = rect.y * s;
        let rw = rect.w * s;
        let rh = rect.h * s;
        let r = (radius * s).min(rw * 0.5).min(rh * 0.5).max(0.0);
        let stroke = (thickness * s).max(1.0);
        let half_stroke = stroke * 0.5;
        let hw = rw * 0.5 - half_stroke;
        let hh = rh * 0.5 - half_stroke;
        let cx = rx0 + rw * 0.5;
        let cy = ry0 + rh * 0.5;

        let x0 = ((rx0 - 1.5).floor() as i32).max(self.clip[0]);
        let y0 = ((ry0 - 1.5).floor() as i32).max(self.clip[1]);
        let x1 = ((rx0 + rw + 1.5).ceil() as i32).min(self.clip[2]);
        let y1 = ((ry0 + rh + 1.5).ceil() as i32).min(self.clip[3]);

        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            let qy = py.abs() - (hh - r).max(0.0);
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let qx = px.abs() - (hw - r).max(0.0);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let cov = (half_stroke + 0.5 - d.abs()).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(x, y, color, alpha * cov);
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgb, alpha: f32) {
        let s = self.scale;
        let px_cx = cx * s;
        let px_cy = cy * s;
        let px_r = radius * s;
        let x0 = ((px_cx - px_r - 1.0).floor() as i32).max(self.clip[0]);
        let y0 = ((px_cy - px_r - 1.0).floor() as i32).max(self.clip[1]);
        let x1 = ((px_cx + px_r + 1.0).ceil() as i32).min(self.clip[2]);
        let y1 = ((px_cy + px_r + 1.0).ceil() as i32).min(self.clip[3]);
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - px_cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - px_cx;
                let cov = (px_r + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(x, y, color, alpha * cov);
                }
            }
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Rgb, alpha: f32) {
        let s = self.scale;
        let ax = x0 * s;
        let ay = y0 * s;
        let bx = x1 * s;
        let by = y1 * s;
        let half = (width * s * 0.5).max(0.5);
        let pad = half + 1.5;

        let min_x = (ax.min(bx) - pad).floor() as i32;
        let max_x = (ax.max(bx) + pad).ceil() as i32;
        let min_y = (ay.min(by) - pad).floor() as i32;
        let max_y = (ay.max(by) + pad).ceil() as i32;
        let vx = bx - ax;
        let vy = by - ay;
        let len_sq = vx * vx + vy * vy;

        for y in min_y.max(self.clip[1])..max_y.min(self.clip[3]) {
            let py = y as f32 + 0.5 - ay;
            for x in min_x.max(self.clip[0])..max_x.min(self.clip[2]) {
                let px = x as f32 + 0.5 - ax;
                let t = if len_sq > 0.0001 {
                    ((px * vx + py * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d = (px - vx * t).hypot(py - vy * t);
                let cov = (half + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(x, y, color, alpha * cov);
                }
            }
        }
    }

    /// Draws an astroid / 4-point sparkle centered at `(cx, cy)` with outer arm `r`.
    pub fn draw_sparkle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgb, alpha: f32) {
        let s = self.scale;
        let px_cx = cx * s;
        let px_cy = cy * s;
        let r = (radius * s).max(1.5);
        let x0 = ((px_cx - r - 1.0).floor() as i32).max(self.clip[0]);
        let y0 = ((px_cy - r - 1.0).floor() as i32).max(self.clip[1]);
        let x1 = ((px_cx + r + 1.0).ceil() as i32).min(self.clip[2]);
        let y1 = ((px_cy + r + 1.0).ceil() as i32).min(self.clip[3]);
        for y in y0..y1 {
            let ny = (y as f32 + 0.5 - px_cy).abs() / r;
            for x in x0..x1 {
                let nx = (x as f32 + 0.5 - px_cx).abs() / r;
                // Astroid curve: x^0.62 + y^0.62 <= 1 yields pinched kawaii 4-point star
                let d = (nx.powf(0.62) + ny.powf(0.62) - 1.0) * (r * 0.45);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(x, y, color, alpha * cov);
                }
            }
        }
    }

    /// Draws a filled triangle (`x0,y0 -> x1,y1 -> x2,y2` in logical px) with simple AA.
    pub fn fill_triangle(
        &mut self,
        p0: [f32; 2],
        p1: [f32; 2],
        p2: [f32; 2],
        color: Rgb,
        alpha: f32,
    ) {
        let s = self.scale;
        let a = [p0[0] * s, p0[1] * s];
        let b = [p1[0] * s, p1[1] * s];
        let c = [p2[0] * s, p2[1] * s];
        let min_x = (a[0].min(b[0]).min(c[0]) - 1.0).floor() as i32;
        let max_x = (a[0].max(b[0]).max(c[0]) + 1.0).ceil() as i32;
        let min_y = (a[1].min(b[1]).min(c[1]) - 1.0).floor() as i32;
        let max_y = (a[1].max(b[1]).max(c[1]) + 1.0).ceil() as i32;

        let edge_dist = |p: [f32; 2], u: [f32; 2], v: [f32; 2]| -> f32 {
            let ex = v[0] - u[0];
            let ey = v[1] - u[1];
            let len = ex.hypot(ey).max(1e-4);
            ((p[0] - u[0]) * ey - (p[1] - u[1]) * ex) / len
        };
        let area_sign = if edge_dist(c, a, b) >= 0.0 { 1.0 } else { -1.0 };

        for y in min_y.max(self.clip[1])..max_y.min(self.clip[3]) {
            for x in min_x.max(self.clip[0])..max_x.min(self.clip[2]) {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let d0 = edge_dist(p, a, b) * area_sign;
                let d1 = edge_dist(p, b, c) * area_sign;
                let d2 = edge_dist(p, c, a) * area_sign;
                let min_d = d0.min(d1).min(d2);
                let cov = (min_d + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(x, y, color, alpha * cov);
                }
            }
        }
    }
}
