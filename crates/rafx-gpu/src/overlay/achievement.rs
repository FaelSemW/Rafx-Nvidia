//! Xbox-style achievement unlock popup toast with sequential queuing,
//! smooth 60fps slide+fade animation, and embedded chime playback.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::canvas::Canvas;
use super::geometry::Rect;
use super::text::{self, Face};
use super::theme::{Rgb, Theme};

pub const CARD_W: f32 = 412.0;
pub const CARD_H: f32 = 72.0;

const FADE_IN: Duration = Duration::from_millis(320);
const HOLD: Duration = Duration::from_millis(4230);
const FADE_OUT: Duration = Duration::from_millis(450);
const TOTAL: Duration = Duration::from_millis(5000);
const SLIDE_PX: f32 = 16.0;

static CHIME_WAV: &[u8] = include_bytes!("assets/xbox_chime.wav");

/// An unlocked achievement queued for display in the in-game Xbox toast overlay.
#[derive(Clone, Debug, PartialEq)]
pub struct AchievementToast {
    pub id: u32,
    pub header: String,
    pub title: String,
    pub badge: String,
    pub is_platinum: bool,
}

impl AchievementToast {
    /// Rasterizes the Xbox Series-inspired rounded capsule toast into an RGBA8 canvas.
    pub fn draw(&self, _theme: Theme, opacity_percent: u32, scale: f32) -> Canvas {
        let mut canvas = Canvas::new(CARD_W, CARD_H, scale);
        let bg_alpha = (Theme::backdrop_alpha(opacity_percent) as f32 / 255.0).max(0.92);
        let outer = Rect::new(1.0, 1.0, CARD_W - 2.0, CARD_H - 2.0);
        let radius = (CARD_H - 2.0) * 0.5;

        // Authentic dark obsidian capsule with subtle green (or gold for 100%) Xbox accent rim.
        let bg = Rgb::hex(0x101713);
        let sheen = if self.is_platinum { Rgb::hex(0x211b10) } else { Rgb::hex(0x16241b) };
        let ring = if self.is_platinum { Rgb::hex(0xf3c874) } else { Rgb::hex(0x107c10) };
        let rim = if self.is_platinum { Rgb::hex(0xf3c874) } else { Rgb::hex(0x2ec84a) };
        let header_ink = if self.is_platinum { Rgb::hex(0xf5d487) } else { Rgb::hex(0x52e06b) };

        canvas.fill_rounded_rect(outer, radius, bg, bg_alpha);
        canvas.fill_rounded_rect(
            Rect::new(3.0, 2.0, CARD_W - 6.0, 28.0),
            14.0,
            sheen,
            bg_alpha * 0.55,
        );
        canvas.stroke_rounded_rect(outer, radius, 1.4, rim, 0.85);

        // Left circular Xbox trophy medallion.
        let cx = 37.0;
        let cy = CARD_H * 0.5;
        canvas.fill_circle(cx, cy, 24.0, rim, 0.25);
        canvas.fill_circle(cx, cy, 21.0, ring, 1.0);
        canvas.fill_circle(cx, cy, 17.0, Rgb::hex(0x0b110d), 0.26);
        draw_trophy(&mut canvas, cx, cy, Rgb::hex(0xfafcff));

        // Right badge chip (e.g. `#14` or `100%`).
        let badge_pad = 16.0;
        let badge_text = if self.badge.is_empty() {
            format!("#{:02}", self.id)
        } else {
            self.badge.clone()
        };
        let bw = (text::measure(Face::Bold, 11.5, &badge_text) + 16.0).clamp(44.0, 88.0);
        let bx = CARD_W - badge_pad - bw - 4.0;
        let by = (CARD_H - 24.0) * 0.5;
        let badge_rect = Rect::new(bx, by, bw, 24.0);
        canvas.fill_rounded_rect(badge_rect, 12.0, rim, 0.16);
        canvas.stroke_rounded_rect(badge_rect, 12.0, 1.0, rim, 0.72);
        let btw = text::measure(Face::Bold, 11.5, &badge_text);
        text::draw_elided(
            &mut canvas,
            Face::Bold,
            11.5,
            bx + (bw - btw.min(bw - 8.0)) * 0.5,
            by + 5.0,
            bw - 8.0,
            header_ink,
            1.0,
            &badge_text,
        );

        let text_x = 70.0;
        let max_text_w = (bx - text_x - 10.0).max(80.0);
        text::draw_elided(
            &mut canvas,
            Face::Bold,
            13.5,
            text_x,
            14.5,
            max_text_w,
            header_ink,
            1.0,
            &self.header,
        );
        text::draw_elided(
            &mut canvas,
            Face::SemiBold,
            13.0,
            text_x,
            37.0,
            max_text_w,
            Rgb::hex(0xf5effb),
            1.0,
            &self.title,
        );
        if self.is_platinum {
            canvas.draw_sparkle(CARD_W - 14.0, 15.0, 4.2, rim, 0.9);
        }

        canvas
    }
}

fn draw_trophy(canvas: &mut Canvas, cx: f32, cy: f32, color: Rgb) {
    // Cup bowl + rim
    canvas.fill_rounded_rect(Rect::new(cx - 6.5, cy - 8.5, 13.0, 8.5), 3.0, color, 1.0);
    canvas.fill_rounded_rect(Rect::new(cx - 7.5, cy - 9.0, 15.0, 2.2), 1.0, color, 1.0);
    // Left & right handles
    canvas.stroke_rounded_rect(Rect::new(cx - 10.0, cy - 7.5, 4.2, 5.2), 2.0, 1.5, color, 0.95);
    canvas.stroke_rounded_rect(Rect::new(cx + 5.8, cy - 7.5, 4.2, 5.2), 2.0, 1.5, color, 0.95);
    // Stem + pedestal base
    canvas.fill_rect(Rect::new(cx - 1.6, cy - 0.5, 3.2, 5.0), color, 1.0);
    canvas.fill_rounded_rect(Rect::new(cx - 5.2, cy + 4.2, 10.4, 2.6), 1.2, color, 1.0);
    // Inner sparkle glint on cup
    canvas.draw_sparkle(cx + 2.5, cy - 5.5, 2.0, Rgb::hex(0x107c10), 0.75);
}

struct ActiveToast {
    started: Instant,
}

struct QueueState {
    active: Option<ActiveToast>,
    pending: VecDeque<AchievementToast>,
}

static STATE: Mutex<QueueState> = Mutex::new(QueueState {
    active: None,
    pending: VecDeque::new(),
});

static HAS_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn enabled() -> bool {
    !matches!(
        std::env::var("RAFX_ACHIEVEMENTS").ok().as_deref().map(str::trim),
        Some("0" | "off" | "false" | "no" | "OFF" | "FALSE" | "NO")
    )
}

pub fn sound_enabled() -> bool {
    !matches!(
        std::env::var("RAFX_ACHIEVEMENT_SOUND").ok().as_deref().map(str::trim),
        Some("0" | "off" | "false" | "no" | "OFF" | "FALSE" | "NO")
    )
}

pub fn is_top_position() -> bool {
    matches!(
        std::env::var("RAFX_ACHIEVEMENT_POS").ok().as_deref().map(str::trim),
        Some("top" | "TOP" | "Top")
    )
}

pub(crate) fn has_active() -> bool {
    HAS_ACTIVE.load(Ordering::Acquire)
}

/// Plays the embedded Xbox-inspired achievement chime asynchronously via `winmm`.
pub fn play_chime() {
    if !sound_enabled() {
        return;
    }
    #[cfg(windows)]
    {
        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_MEMORY: u32 = 0x0004;
        #[link(name = "winmm")]
        unsafe extern "system" {
            fn PlaySoundW(psz_sound: *const u16, hmod: *const core::ffi::c_void, fdw_sound: u32) -> i32;
        }
        let _ = std::thread::Builder::new().name("rafx-ach-chime".into()).spawn(|| {
            // SAFETY: `CHIME_WAV` is a `'static` PCM WAV slice with `SND_MEMORY | SND_ASYNC`.
            unsafe {
                PlaySoundW(
                    CHIME_WAV.as_ptr().cast::<u16>(),
                    std::ptr::null(),
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                );
            }
        });
    }
}

/// Enqueues an achievement unlock toast for immediate in-game Xbox-style presentation.
pub fn push(toast: AchievementToast) {
    if !enabled() {
        return;
    }
    let mut activate_now = None;
    {
        let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if g.active.is_none() {
            g.active = Some(ActiveToast { started: Instant::now() });
            HAS_ACTIVE.store(true, Ordering::Release);
            activate_now = Some(toast);
        } else {
            g.pending.push_back(toast);
            HAS_ACTIVE.store(true, Ordering::Release);
        }
    }
    if let Some(first) = activate_now {
        super::show_achievement(first);
        play_chime();
    }
}

/// Advances the active Xbox achievement animation on each frame present and transitions
/// smoothly to any pending queued unlocks. Returns `(alpha_mul, y_offset_logical)` when visible.
pub(crate) fn tick_frame() -> Option<(f32, f32)> {
    let now = Instant::now();
    let mut next_toast = None;
    let mut cleared = false;
    let result = {
        let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = &g.active {
            let elapsed = now.saturating_duration_since(active.started);
            if elapsed >= TOTAL {
                if let Some(queued) = g.pending.pop_front() {
                    g.active = Some(ActiveToast { started: now });
                    next_toast = Some(queued);
                    Some((0.0, slide_dir() * SLIDE_PX))
                } else {
                    g.active = None;
                    HAS_ACTIVE.store(false, Ordering::Release);
                    cleared = true;
                    None
                }
            } else {
                Some(animation_curve(elapsed))
            }
        } else if let Some(queued) = g.pending.pop_front() {
            g.active = Some(ActiveToast { started: now });
            next_toast = Some(queued);
            Some((0.0, slide_dir() * SLIDE_PX))
        } else {
            HAS_ACTIVE.store(false, Ordering::Release);
            None
        }
    };
    if cleared {
        super::hide_achievement();
    } else if let Some(next) = next_toast {
        super::show_achievement(next);
        play_chime();
    }
    result
}

#[inline]
fn slide_dir() -> f32 {
    if is_top_position() { -1.0 } else { 1.0 }
}

fn animation_curve(elapsed: Duration) -> (f32, f32) {
    let dir = slide_dir();
    if elapsed < FADE_IN {
        let t = (elapsed.as_secs_f32() / FADE_IN.as_secs_f32()).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3);
        (ease, dir * SLIDE_PX * (1.0 - ease))
    } else if elapsed < FADE_IN + HOLD {
        (1.0, 0.0)
    } else {
        let out_t = ((elapsed - FADE_IN - HOLD).as_secs_f32() / FADE_OUT.as_secs_f32()).clamp(0.0, 1.0);
        let alpha = 1.0 - out_t * out_t;
        (alpha.max(0.0), dir * SLIDE_PX * 0.5 * out_t)
    }
}
