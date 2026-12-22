//! Layer overlays composited directly on the D3D12 back buffer (`planes::record_rect`):
//! F9 performance HUD in a corner, F10 interactive settings menu centered, and
//! pipeline/bottleneck notices centered at the top edge.

pub mod achievement;
pub mod perf;
pub mod ui;

mod canvas;
mod geometry;
mod notice;
mod perf_view;
mod settings_view;
mod text;
mod theme;
mod widgets;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

use ui::{Notice, PerfView, Point, Pool, SettingsTransform, SettingsView, Theme, Vram};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft = 0,
    TopRight = 1,
    BottomLeft = 2,
    BottomRight = 3,
}

impl Corner {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::TopRight,
            2 => Self::BottomLeft,
            3 => Self::BottomRight,
            _ => Self::TopLeft,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "top-right" | "tr" => Self::TopRight,
            "bottom-left" | "bl" => Self::BottomLeft,
            "bottom-right" | "br" => Self::BottomRight,
            _ => Self::TopLeft,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Corner = 0,
    Top = 1,
    Middle = 2,
    Achievement = 3,
}

const PLACES: [Place; 4] = [Place::Corner, Place::Top, Place::Middle, Place::Achievement];

enum Content {
    Corner(PerfView),
    Top(Notice),
    Middle(SettingsView),
    Achievement(achievement::AchievementToast),
}

struct SlotState {
    rev: AtomicU64,
    shown: AtomicBool,
    content: Mutex<Option<(u64, Content)>>,
}

impl SlotState {
    const fn empty() -> Self {
        Self {
            rev: AtomicU64::new(1),
            shown: AtomicBool::new(false),
            content: Mutex::new(None),
        }
    }
}

static SLOTS: [SlotState; 4] = [
    SlotState::empty(),
    SlotState::empty(),
    SlotState::empty(),
    SlotState::empty(),
];

static PANEL_CORNER: AtomicU32 = AtomicU32::new(u32::MAX);
static PANEL_SCALE: AtomicU32 = AtomicU32::new(u32::MAX);
static MENU_SCALE: AtomicU32 = AtomicU32::new(u32::MAX);
static OPACITY_PERCENT: AtomicU32 = AtomicU32::new(u32::MAX);

static PIPELINE_TOP_ACTIVE: AtomicBool = AtomicBool::new(false);
static MENU_TRANSFORM: Mutex<Option<(u64, u64, SettingsTransform)>> = Mutex::new(None);
static MENU_LAYOUT_SIG: AtomicU64 = AtomicU64::new(0);

fn theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(Theme::from_env)
}

fn ensure_layout_init() {
    if PANEL_CORNER.load(Ordering::Relaxed) == u32::MAX {
        let layout_env = std::env::var("RAFX_PERF_LAYOUT").unwrap_or_default();
        let (corner_str, scale_opt) = layout_env.split_once(',').unwrap_or((&layout_env, ""));
        let corner = Corner::parse(corner_str);
        let _ = PANEL_CORNER.compare_exchange(u32::MAX, corner as u32, Ordering::SeqCst, Ordering::Relaxed);

        let scale_env = std::env::var("RAFX_PANEL_SCALE")
            .ok()
            .and_then(|s| s.trim().trim_end_matches('%').parse::<u32>().ok())
            .or_else(|| scale_opt.trim().trim_end_matches('%').parse::<u32>().ok())
            .unwrap_or(100)
            .clamp(50, 175);
        let _ = PANEL_SCALE.compare_exchange(u32::MAX, scale_env, Ordering::SeqCst, Ordering::Relaxed);
    }
    if MENU_SCALE.load(Ordering::Relaxed) == u32::MAX {
        let scale = std::env::var("RAFX_MENU_SCALE")
            .ok()
            .and_then(|s| s.trim().trim_end_matches('%').parse::<u32>().ok())
            .unwrap_or(100)
            .clamp(75, 125);
        let _ = MENU_SCALE.compare_exchange(u32::MAX, scale, Ordering::SeqCst, Ordering::Relaxed);
    }
    if OPACITY_PERCENT.load(Ordering::Relaxed) == u32::MAX {
        let op = std::env::var("RAFX_OVERLAY_OPACITY")
            .ok()
            .and_then(|s| s.trim().trim_end_matches('%').parse::<u32>().ok())
            .unwrap_or(88)
            .clamp(40, 100);
        let _ = OPACITY_PERCENT.compare_exchange(u32::MAX, op, Ordering::SeqCst, Ordering::Relaxed);
    }
}

pub fn panel_position() -> Corner {
    ensure_layout_init();
    Corner::from_index(PANEL_CORNER.load(Ordering::Relaxed) as usize)
}

pub fn set_panel_position(corner: Corner) {
    ensure_layout_init();
    PANEL_CORNER.store(corner as u32, Ordering::Relaxed);
    SLOTS[Place::Corner as usize].rev.fetch_add(1, Ordering::Release);
}

pub fn panel_scale() -> u32 {
    ensure_layout_init();
    PANEL_SCALE.load(Ordering::Relaxed).clamp(50, 175)
}

pub fn set_panel_scale(percent: u32) {
    ensure_layout_init();
    PANEL_SCALE.store(percent.clamp(50, 175), Ordering::Relaxed);
    SLOTS[Place::Corner as usize].rev.fetch_add(1, Ordering::Release);
}

pub fn menu_scale() -> u32 {
    ensure_layout_init();
    MENU_SCALE.load(Ordering::Relaxed).clamp(75, 125)
}

pub fn set_menu_scale(percent: u32) {
    ensure_layout_init();
    MENU_SCALE.store(percent.clamp(75, 125), Ordering::Relaxed);
    SLOTS[Place::Middle as usize].rev.fetch_add(1, Ordering::Release);
}

pub fn opacity() -> u32 {
    ensure_layout_init();
    OPACITY_PERCENT.load(Ordering::Relaxed).clamp(40, 100)
}

pub fn set_opacity(percent: u32) {
    ensure_layout_init();
    OPACITY_PERCENT.store(percent.clamp(40, 100), Ordering::Relaxed);
    for slot in &SLOTS {
        slot.rev.fetch_add(1, Ordering::Release);
    }
}

fn push_slot(place: Place, content: Content) {
    let slot = &SLOTS[place as usize];
    let rev = slot.rev.fetch_add(1, Ordering::AcqRel) + 1;
    let mut g = slot.content.lock().unwrap_or_else(|e| e.into_inner());
    *g = Some((rev, content));
    slot.shown.store(true, Ordering::Release);
}

fn clear_slot(place: Place) {
    let slot = &SLOTS[place as usize];
    slot.shown.store(false, Ordering::Release);
    let mut g = slot.content.lock().unwrap_or_else(|e| e.into_inner());
    *g = None;
    if place == Place::Middle {
        *MENU_TRANSFORM.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub(crate) fn show_corner_view(view: PerfView) {
    push_slot(Place::Corner, Content::Corner(view));
}

pub(crate) fn hide_corner() {
    clear_slot(Place::Corner);
}

pub(crate) fn show_top_progress(made: u64, of: u64) {
    PIPELINE_TOP_ACTIVE.store(true, Ordering::Release);
    push_slot(
        Place::Top,
        Content::Top(Notice::Progress {
            title: "Compiling pipelines".to_owned(),
            made,
            of,
        }),
    );
}

pub(crate) fn set_perf_alert(notice: Option<Notice>) {
    if PIPELINE_TOP_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    match notice {
        Some(n) => push_slot(Place::Top, Content::Top(n)),
        None => clear_slot(Place::Top),
    }
}

pub(crate) fn hide_top() {
    PIPELINE_TOP_ACTIVE.store(false, Ordering::Release);
    clear_slot(Place::Top);
}

pub fn show_settings(view: SettingsView) {
    let sig = layout_signature(&view);
    MENU_LAYOUT_SIG.store(sig, Ordering::Release);
    push_slot(Place::Middle, Content::Middle(view));
}

pub fn hide() {
    clear_slot(Place::Middle);
}

pub(crate) fn show_achievement(toast: achievement::AchievementToast) {
    push_slot(Place::Achievement, Content::Achievement(toast));
}

pub(crate) fn hide_achievement() {
    clear_slot(Place::Achievement);
}

pub use achievement::{AchievementToast, push as push_achievement};

/// Returns the transform for the currently rasterized F10 overlay if displayed.
pub fn settings_transform() -> Option<SettingsTransform> {
    MENU_TRANSFORM
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .map(|(_, _, tr)| tr)
}

/// Returns `true` when the F10 frame currently transformed matches the latest menu layout
/// (`scroll`, `tab`, entry list). Pure hover/slider-value changes do not invalidate layout.
pub fn settings_point_is_current(_at: Point) -> bool {
    let g = MENU_TRANSFORM.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, drawn_sig, _)) = *g else {
        return false;
    };
    drawn_sig == MENU_LAYOUT_SIG.load(Ordering::Acquire)
}

fn layout_signature(view: &SettingsView) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    view.active_tab.hash(&mut h);
    view.scroll.to_bits().hash(&mut h);
    view.entries.len().hash(&mut h);
    view.vram.is_some().hash(&mut h);
    view.inspector.as_ref().is_some_and(|i| i.can_reset).hash(&mut h);
    for e in &view.entries {
        std::mem::discriminant(e).hash(&mut h);
        if let ui::Entry::Heading { major, .. } = e {
            major.hash(&mut h);
        }
    }
    h.finish()
}

pub(crate) fn pool_color(pool: crate::hostmem::Pool) -> [u8; 3] {
    use crate::hostmem::Pool::*;
    match pool {
        Streamed => [0xf4, 0xa3, 0xc8],
        Textures => [0xc3, 0xab, 0xec],
        Copies => [0x93, 0xe6, 0xc2],
        FedHeap => [0x7d, 0xd3, 0xfc],
        Geometry => [0xf3, 0xc8, 0x74],
        RayTracing => [0xe8, 0x79, 0xf9],
        Bind => [0xa5, 0xb4, 0xfc],
        FrameGen => [0x6e, 0xe7, 0xb7],
        Sharpen => [0xfd, 0xa4, 0xaf],
        RayReconstruction => [0xd8, 0xb4, 0xfe],
        Upload | ReadBack | Diagnostics | AliasPool => [0x94, 0xa3, 0xb8],
    }
}

/// Captures a snapshot of adapter VRAM usage & tracked layer pools for F9 / F10.
pub fn vram_snapshot() -> Option<Vram> {
    let g = crate::host::host().and_then(|h| h.video_memory_groups())?;
    let fig = crate::cardmem::figures();
    let budget = fig.as_ref().map_or(g[0][0], |f| f.budget);
    let target = fig.as_ref().map_or(budget, |f| f.target());
    let used = fig.as_ref().map_or(g[0][1], |f| f.used);
    let host_budget = g[1][0];
    let host_used = g[1][1];
    let account = crate::hostmem::now();
    let pools = account
        .largest(crate::hostmem::Place::Card)
        .into_iter()
        .map(|(pool, bytes)| Pool {
            name: pool.name(),
            bytes,
            color: pool_color(pool),
        })
        .collect();
    Some(Vram {
        used,
        budget,
        target,
        over: budget > 0 && used > budget,
        host_used,
        host_budget,
        pools,
    })
}

pub(crate) fn shown() -> bool {
    SLOTS.iter().any(|s| s.shown.load(Ordering::Acquire)) || achievement::has_active()
}

#[derive(Clone)]
pub(crate) struct Prepared(#[allow(dead_code)] Vec<ID3D12Resource>);

// SAFETY: COM pointers to D3D12 resources are thread-safe to retain/drop across GPU retire.
unsafe impl Send for Prepared {}

struct CachedPanel {
    output: [u32; 2],
    rev: u64,
    texture: ID3D12Resource,
    rect: [i32; 4],
}

static DRAWN: [Mutex<Option<CachedPanel>>; 4] = [const { Mutex::new(None) }; 4];

fn base_dpi_scale(back_height: u32) -> f32 {
    let (dpi, client_h) = crate::host::shown_dpi().unwrap_or((96, back_height));
    let stretch = if client_h > 0 {
        back_height as f32 / client_h as f32
    } else {
        1.0
    };
    (dpi as f32 / 96.0 * stretch).clamp(0.75, 3.0)
}

fn compute_scale(place: Place, width: u32, height: u32) -> f32 {
    let dpi = base_dpi_scale(height);
    match place {
        Place::Middle => {
            let user = menu_scale() as f32 / 100.0;
            let fit_w = (width as f32 * 0.90) / ui::MENU_W;
            let fit_h = (height as f32 * 0.90) / ui::MENU_H;
            let fit = fit_w.min(fit_h).clamp(0.45, 2.5);
            (dpi * user).min(fit).clamp(0.45, 2.5)
        }
        Place::Corner => {
            let user = panel_scale() as f32 / 100.0;
            (dpi * user * 0.92).clamp(0.55, 3.0)
        }
        Place::Top => (dpi * 0.95).clamp(0.55, 2.5),
        Place::Achievement => (dpi * 0.96).clamp(0.55, 2.4),
    }
}

fn upload_canvas(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    canvas: &ui::Canvas,
) -> Option<(ID3D12Resource, ID3D12Resource)> {
    let tex_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(canvas.width),
        Height: canvas.height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: valid device & texture desc.
    unsafe {
        host.device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &tex_desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut texture,
            )
            .ok()?;
    }
    let texture = texture?;
    crate::hostmem::committed(crate::hostmem::Pool::Copies, &heap, &texture);

    let row_bytes = canvas.width as usize * 4;
    let pitch = row_bytes.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as usize);
    let (upload, ptr) = host.upload_buffer(crate::hostmem::Pool::Upload, (pitch * canvas.height as usize) as u64)?;
    // SAFETY: mapped buffer holds `pitch * height` bytes.
    unsafe {
        for y in 0..canvas.height as usize {
            std::ptr::copy_nonoverlapping(
                canvas.data.as_ptr().add(y * row_bytes),
                ptr.add(y * pitch),
                row_bytes,
            );
        }
    }

    let src = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: borrowed pointer live until retired.
        pResource: unsafe { std::mem::transmute_copy(&upload) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
                    Width: canvas.width,
                    Height: canvas.height,
                    Depth: 1,
                    RowPitch: pitch as u32,
                },
            },
        },
    };
    let dst = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: borrowed pointer held in cache and retired list.
        pResource: unsafe { std::mem::transmute_copy(&texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    // SAFETY: list is open; upload copies into COPY_DEST texture, then barriers to SRV.
    unsafe {
        list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
        list.ResourceBarrier(&[crate::host::transition(
            &texture,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        )]);
    }
    Some((texture, upload))
}

fn place_rect(place: Place, pw: u32, ph: u32, out_w: u32, out_h: u32, inset: i32) -> [i32; 4] {
    let w = pw as i32;
    let h = ph as i32;
    let ow = out_w as i32;
    let oh = out_h as i32;
    let (x, y) = match place {
        Place::Middle => (((ow - w) / 2).max(0), ((oh - h) / 2).max(0)),
        Place::Top => (((ow - w) / 2).max(0), inset.max(0)),
        Place::Achievement => {
            let cx = ((ow - w) / 2).max(0);
            if achievement::is_top_position() {
                (cx, (inset + inset / 2).max(20))
            } else {
                (cx, (oh - h - inset * 2 - 4).max(0))
            }
        }
        Place::Corner => match panel_position() {
            Corner::TopLeft => (inset, inset),
            Corner::TopRight => ((ow - w - inset).max(0), inset),
            Corner::BottomLeft => (inset, (oh - h - inset).max(0)),
            Corner::BottomRight => ((ow - w - inset).max(0), (oh - h - inset).max(0)),
        },
    };
    [x, y, (x + w).min(ow), (y + h).min(oh)]
}

/// Composites visible overlays onto `back` (in `D3D12_RESOURCE_STATE_RENDER_TARGET` state).
/// Returns resources that must outlive `list` GPU execution.
pub(crate) fn record(
    host: &crate::host::Host,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    width: u32,
    height: u32,
) -> Option<Prepared> {
    if width < 64 || height < 64 {
        return None;
    }
    let ach_anim = achievement::tick_frame();
    let mut keep = Vec::new();
    for place in PLACES {
        let slot = &SLOTS[place as usize];
        if !slot.shown.load(Ordering::Acquire) {
            *DRAWN[place as usize].lock().unwrap_or_else(|e| e.into_inner()) = None;
            continue;
        }
        if place == Place::Achievement && ach_anim.is_none() {
            continue;
        }

        let slot_rev = slot.rev.load(Ordering::Acquire);
        let mut cache = DRAWN[place as usize].lock().unwrap_or_else(|e| e.into_inner());
        let needs_upload = cache.as_ref().is_none_or(|c| c.output != [width, height] || c.rev != slot_rev);

        if needs_upload {
            let content_guard = slot.content.lock().unwrap_or_else(|e| e.into_inner());
            let Some((rev, ref content)) = *content_guard else {
                *cache = None;
                continue;
            };
            let op = opacity();
            let scale = compute_scale(place, width, height);
            let t = *theme();
            let (canvas, layout_sig) = match content {
                Content::Corner(view) => (view.draw(t, op, scale), 0),
                Content::Top(notice) => (notice.draw(t, op, scale), 0),
                Content::Middle(view) => (view.draw(t, scale), layout_signature(view)),
                Content::Achievement(toast) => (toast.draw(t, op, scale), 0),
            };
            drop(content_guard);

            let Some((tex, upload)) = upload_canvas(host, list, &canvas) else {
                continue;
            };
            let inset = (16.0 * base_dpi_scale(height)).round() as i32;
            let rect = place_rect(place, canvas.width, canvas.height, width, height, inset);

            if let Some(old) = cache.replace(CachedPanel {
                output: [width, height],
                rev,
                texture: tex,
                rect,
            }) {
                keep.push(old.texture);
            }
            keep.push(upload);

            if place == Place::Middle {
                *MENU_TRANSFORM.lock().unwrap_or_else(|e| e.into_inner()) = Some((
                    rev,
                    layout_sig,
                    SettingsTransform {
                        output: [width, height],
                        rect,
                        scale,
                    },
                ));
            }
        }

        if let Some(panel) = cache.as_ref() {
            let (draw_rect, alpha_mul) = if place == Place::Achievement {
                let (alpha, y_off) = ach_anim.unwrap_or((1.0, 0.0));
                let scale = compute_scale(Place::Achievement, width, height);
                let dy = (y_off * scale).round() as i32;
                let mut r = panel.rect;
                r[1] = (r[1] + dy).clamp(0, height as i32);
                r[3] = (r[3] + dy).clamp(0, height as i32);
                (r, alpha)
            } else {
                (panel.rect, 1.0)
            };
            if alpha_mul > 0.002
                && crate::planes::record_rect_alpha(host, list, back, format, &panel.texture, draw_rect, alpha_mul)
            {
                keep.push(panel.texture.clone());
            }
        }
    }

    (!keep.is_empty()).then_some(Prepared(keep))
}
