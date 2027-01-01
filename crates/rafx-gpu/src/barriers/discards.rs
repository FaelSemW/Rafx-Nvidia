//! Zero-initialisation of discarded textures in the shared alias pool (`RAFX_DISCARD_ZERO`).
//!
//! Adapted from Bedrock / larp-more-better / PengVIn (`crates/larp-gpu/src/barriers/discards.rs`,
//! GPL-3.0-or-later).
//!
//! On the console, a barrier out of `LAYOUT_UNDEFINED` with `D3D12_BARRIER_FLAG_DISCARD`
//! resets compressed metadata to "cleared", so subsequent reads observe zeros.
//! On PC cards using shared alias-pool heaps (`crate::poolheap`, e.g. 8 GiB cards),
//! overlapping placed textures retain the prior resident texture's bytes — producing
//! green/yellow blocks in focus view or colored fringes on night water.
//!
//! Color targets get zeroed via `ClearRenderTargetView` on graphics lists;
//! UAV/non-RTV textures and compute lists get copied from an 8 MiB shared zero
//! buffer. Depth textures and swap-to-copy/resolve destinations are left as-is.
//!
//! Controlled by `RAFX_DISCARD_ZERO` (default on) and `RAFX_DISCARD_FIRST_USE`
//! (default on: adds `DISCARD` on a pooled target/depth texture's first transition
//! from `LAYOUT_UNDEFINED`).

use std::ops::Range;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

use super::{
    ACCESS_COMMON, ACCESS_COPY_DEST, ACCESS_NO_ACCESS, ACCESS_RENDER_TARGET, ALL_SUBRESOURCES,
    BARRIER_FLAG_DISCARD, FULL, LAYOUT_COPY_DEST, LAYOUT_RENDER_TARGET, LAYOUT_RESOLVE_DEST,
    LAYOUT_UNDEFINED, LAYOUT_UNORDERED_ACCESS, Read, SYNC_ALL, SYNC_COPY, SYNC_NONE,
    SYNC_RENDER_TARGET, Texture, WHOLE, access_covers, has_split, record,
    sanitize_compute_texture, subresource_in_range, subresources_overlap, sync_covers,
};
use crate::host::{Host, HostList};
use crate::resource::HostTexture;

mod whole;

pub(crate) fn zeros_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::enabled_by_default("RAFX_DISCARD_ZERO"))
}

fn first_use_discard_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::enabled_by_default("RAFX_DISCARD_FIRST_USE"))
}

const TARGET: u32 = 0x1;
const DEPTH: u32 = 0x2;
const UNORDERED: u32 = 0x4;

/// Per-texture metadata attached to alias-pooled host textures (`HostTexture::pooled`).
pub(crate) struct Pooled {
    desc: D3D12_RESOURCE_DESC,
    untouched: AtomicU64,
    footprints: OnceLock<Box<[D3D12_PLACED_SUBRESOURCE_FOOTPRINT]>>,
    kind: whole::Kind,
    whole: OnceLock<bool>,
}

impl Pooled {
    /// Creates alias-pool tracking metadata for a placed `HostTexture`.
    pub(crate) fn new(desc: D3D12_RESOURCE_DESC, shape: [u32; 3], format: u32) -> Pooled {
        let desc = D3D12_RESOURCE_DESC {
            Alignment: 0,
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            ..desc
        };
        let compressed = desc.Flags.0 as u32 & (TARGET | DEPTH) != 0;
        let untouched = if compressed {
            subresource_bits(shape, WHOLE).unwrap_or(0)
        } else {
            0
        };
        let [levels, slices, _] = shape;
        let volume = desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D;
        let depth = if volume {
            u32::from(desc.DepthOrArraySize)
        } else {
            1
        };
        let kind = whole::Kind {
            format,
            size: [desc.Width as u32, desc.Height],
            rest: [depth, levels, slices],
        };
        Pooled {
            desc,
            untouched: AtomicU64::new(untouched),
            footprints: OnceLock::new(),
            kind,
            whole: OnceLock::new(),
        }
    }

    fn written_whole(&self) -> bool {
        if let Some(&known) = self.whole.get() {
            return known;
        }
        let Some(sizes) = whole::sizes() else {
            return false;
        };
        *self
            .whole
            .get_or_init(|| whole::written_whole(&self.kind, sizes))
    }
}

/// Scratch state kept inside `super::Read` across barrier calls.
#[derive(Default)]
pub(super) struct Zeros {
    discarded: Vec<usize>,
    first_uses: Vec<usize>,
    picks: Vec<Pick>,
    ahead: Vec<Texture>,
    to_copy: Vec<Texture>,
    behind: Vec<Texture>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Pick {
    at: usize,
    last: usize,
    copied: bool,
}

impl Zeros {
    pub(super) fn clear(&mut self) {
        self.discarded.clear();
        self.first_uses.clear();
        self.picks.clear();
    }

    pub(super) fn note(&mut self, pooled: &Pooled, at: usize, layout: [u32; 2], flags: u32) {
        let taken = layout[0] == LAYOUT_UNDEFINED && layout[1] != LAYOUT_UNDEFINED;
        if taken && flags & BARRIER_FLAG_DISCARD != 0 {
            self.discarded.push(at);
        }
        if pooled.untouched.load(Relaxed) != 0 {
            self.first_uses.push(at);
        }
    }

    fn plan(&mut self, textures: &[Texture]) {
        let Zeros { picks, ahead, to_copy, behind, .. } = self;
        ahead.clear();
        to_copy.clear();
        behind.clear();
        ahead.extend_from_slice(textures);
        for pick in picks.iter() {
            let end = textures[pick.last];
            let (sync, access) = follows(&end);
            if pick.copied {
                ahead[pick.last].sync[1] = sync;
                ahead[pick.last].access[1] = access;
                to_copy.push(Texture {
                    sync: [SYNC_ALL, SYNC_COPY],
                    access: [access, ACCESS_COPY_DEST],
                    layout: [end.layout[1], LAYOUT_COPY_DEST],
                    flags: 0,
                    ..end
                });
                behind.push(Texture {
                    sync: [SYNC_COPY, sync],
                    access: [ACCESS_COPY_DEST, access],
                    layout: [LAYOUT_COPY_DEST, end.layout[1]],
                    flags: 0,
                    ..end
                });
                continue;
            }
            for later in &mut ahead[pick.at + 1..=pick.last] {
                if later.resource == end.resource && later.sub == end.sub {
                    later.resource = std::ptr::null_mut();
                }
            }
            let drawn = end.layout[1] == LAYOUT_RENDER_TARGET;
            let named = drawn
                && sync_covers(sync, SYNC_RENDER_TARGET)
                && access_covers(access, ACCESS_RENDER_TARGET);
            let first = &mut ahead[pick.at];
            first.sync[1] = if named { sync } else { SYNC_RENDER_TARGET };
            first.access[1] = if named { access } else { ACCESS_RENDER_TARGET };
            first.layout[1] = LAYOUT_RENDER_TARGET;
            if !drawn {
                behind.push(Texture {
                    sync: [SYNC_RENDER_TARGET, sync],
                    access: [ACCESS_RENDER_TARGET, access],
                    layout: [LAYOUT_RENDER_TARGET, end.layout[1]],
                    flags: 0,
                    ..end
                });
            }
        }
        ahead.retain(|t| !t.resource.is_null());
    }

    fn for_compute(&mut self) {
        for barrier in self.ahead.iter_mut().chain(&mut self.to_copy).chain(&mut self.behind) {
            *barrier = sanitize_compute_texture(barrier);
        }
    }
}

fn follows(end: &Texture) -> (u32, u32) {
    if end.sync[1] == SYNC_NONE || end.access[1] == ACCESS_NO_ACCESS {
        (SYNC_ALL, ACCESS_COMMON)
    } else {
        (end.sync[1], end.access[1])
    }
}

fn chain_end(textures: &[Texture], at: usize) -> Option<usize> {
    let picked = &textures[at];
    let mut last = at;
    for (i, t) in textures.iter().enumerate().filter(|(_, t)| t.resource == picked.resource) {
        if t.sub != picked.sub {
            if subresources_overlap(t.sub, picked.sub) {
                return None;
            }
        } else if t.sync.iter().any(|sync| sync & super::SYNC_SPLIT != 0) {
            return None;
        } else {
            last = i;
        }
    }
    (textures[last].layout[1] != LAYOUT_UNDEFINED).then_some(last)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    Cleared,
    Copied,
    Depth,
    Samples,
    Filled,
    Parts,
    Whole,
    Other,
}

const FATES: usize = 8;

fn fate(desc: &D3D12_RESOURCE_DESC, layout: u32, compute: bool) -> Fate {
    let made = desc.Flags.0 as u32;
    if made & DEPTH != 0 {
        Fate::Depth
    } else if desc.SampleDesc.Count > 1 {
        Fate::Samples
    } else if matches!(layout, LAYOUT_COPY_DEST | LAYOUT_RESOLVE_DEST | 23 | 29) {
        Fate::Filled
    } else if made & TARGET != 0 && !compute && clear_format(desc.Format.0 as u32).is_some() {
        Fate::Cleared
    } else if made & (TARGET | UNORDERED) != 0 {
        Fate::Copied
    } else {
        Fate::Other
    }
}

fn clear_format(format: u32) -> Option<u32> {
    Some(match format {
        1 => 2,
        9 => 10,
        15 => 16,
        23 => 24,
        27 => 28,
        33 => 34,
        39 => 41,
        48 => 49,
        53 => 54,
        60 => 61,
        90 => 87,
        92 => 88,
        5 | 19 | 44 | 70 | 73 | 76 | 79 | 82 | 94 | 97 => return None,
        _ => format,
    })
}

fn subresource_bits(shape: [u32; 3], sub: [u32; 6]) -> Option<u64> {
    let [mips, slices, planes] = shape;
    let total = mips.checked_mul(slices)?.checked_mul(planes)?;
    if total == 0 || total > 64 {
        return None;
    }
    let named = (0..total).filter(|&i| subresource_in_range(shape, sub, i));
    Some(named.fold(0, |bits, i| bits | (1u64 << i)))
}

fn may_discard(flags: u32, compute: bool) -> bool {
    !compute || flags & UNORDERED != 0
}

/// Adds `D3D12_BARRIER_FLAG_DISCARD` on the first transition out of `LAYOUT_UNDEFINED`
/// for untouched target/depth textures in the shared alias pool so stale compression
/// metadata from a prior resident texture is never inherited.
pub(super) fn prepare(read: &mut Read, compute: bool) {
    let Read { zeros, textures, copies, says, .. } = read;
    if zeros.first_uses.is_empty() {
        return;
    }
    let on = first_use_discard_enabled();
    for &at in &zeros.first_uses {
        let copy = &copies[says[at].0];
        let Some(pooled) = copy.pooled() else {
            continue;
        };
        let entry = &mut textures[at];
        let named = subresource_bits(copy.shape(), entry.sub).unwrap_or(0);
        let untouched = pooled.untouched.fetch_and(!named, Relaxed);
        if named == 0 || untouched & named != named || entry.flags & BARRIER_FLAG_DISCARD != 0 {
            continue;
        }
        if entry.layout[0] != LAYOUT_UNDEFINED || entry.layout[1] == LAYOUT_UNDEFINED {
            FIRST_USES[1].fetch_add(1, Relaxed);
        } else if on && may_discard(pooled.desc.Flags.0 as u32, compute) {
            entry.flags |= BARRIER_FLAG_DISCARD;
            FIRST_USES[0].fetch_add(1, Relaxed);
        }
    }
}

/// Selects discarded alias-pool textures that require explicit zero-initialisation
/// and marks them as written by the recording list.
pub(super) fn choose(read: &mut Read, compute: bool) -> bool {
    let Read { zeros, textures, copies, says, .. } = read;
    if zeros.discarded.is_empty() || !zeros_enabled() {
        return false;
    }
    for &at in &zeros.discarded {
        let entry = textures[at];
        let picked = |p: &Pick| textures[p.at].resource == entry.resource && textures[p.at].sub == entry.sub;
        if zeros.picks.iter().any(picked) {
            continue;
        }
        let Some(pooled) = copies[says[at].0].pooled() else {
            continue;
        };
        let mut becomes = fate(&pooled.desc, entry.layout[1], compute);
        if matches!(becomes, Fate::Cleared | Fate::Copied) {
            let copied = becomes == Fate::Copied;
            let left = |last: usize| {
                let written_next = |i: usize| textures[i].layout[1] == LAYOUT_UNORDERED_ACCESS;
                copied
                    && written_next(at)
                    && written_next(last)
                    && whole::sorts()
                    && pooled.written_whole()
            };
            match chain_end(textures, at) {
                None => becomes = Fate::Parts,
                Some(last) if left(last) => becomes = Fate::Whole,
                Some(_) if copied && zero_buffer().is_none() => becomes = Fate::Other,
                Some(last) => {
                    zeros.picks.push(Pick { at, last, copied });
                    says[at].1 = true;
                }
            }
        }
        tally(becomes);
    }
    !zeros.picks.is_empty()
}

/// Emits barriers, render-target clears, and zero-buffer copies for the discards
/// chosen by [`choose`].
pub(super) fn give(list: &HostList, read: &mut Read) {
    let Read { zeros, textures, copies, says, kept, .. } = read;
    let Some(host) = crate::host::host() else {
        return record(&list.list7, kept, textures);
    };
    zeros.plan(textures);
    if list.compute {
        zeros.for_compute();
    }
    crate::cardzones::own(list, "layer: zeros for textures the title discards");
    if zeros.picks.iter().any(|p| textures[p.at].sync[0] == SYNC_NONE) {
        kept.retain(|&g| has_split(g));
        kept.insert(0, FULL);
    }
    record(&list.list7, kept, &zeros.ahead);
    for pick in zeros.picks.iter().filter(|p| !p.copied) {
        clear_target(host, list, &copies[says[pick.at].0], textures[pick.at].sub);
    }
    if !zeros.to_copy.is_empty() {
        record(&list.list7, &[], &zeros.to_copy);
        for pick in zeros.picks.iter().filter(|p| p.copied) {
            copy_zeros(host, list, &copies[says[pick.at].0], textures[pick.at].sub);
        }
    }
    if !zeros.behind.is_empty() {
        record(&list.list7, &[], &zeros.behind);
    }
}

fn levels_and_slices(mips: u32, slices: u32, sub: [u32; 6]) -> (Range<u32>, Range<u32>) {
    let cut = |first: u32, count: u32, end: u32| first.min(end)..first.saturating_add(count).min(end);
    if sub[1] != 0 {
        let planes = cut(sub[4], sub[5], 1).len() as u32;
        (cut(sub[0], sub[1], mips), cut(sub[2], sub[3] * planes, slices))
    } else if sub[0] == ALL_SUBRESOURCES {
        (0..mips, 0..slices)
    } else {
        (cut(sub[0] % mips, 1, mips), cut(sub[0] / mips, 1, slices))
    }
}

fn clear_target(host: &Host, list: &HostList, copy: &HostTexture, sub: [u32; 6]) {
    let Some(pooled) = copy.pooled() else {
        return;
    };
    let [mips, slices, _] = copy.shape();
    let (levels, layers) = levels_and_slices(mips, slices, sub);
    if layers.is_empty() {
        return;
    }
    for level in levels {
        let Some(view) = target_view(&pooled.desc, level, &layers) else {
            return;
        };
        let target = host.rtv(0, Some(&copy.texture), Some(&view));
        // SAFETY: an open graphics list holding `copy` and a valid RTV covering `level`/`layers`.
        unsafe { list.list.ClearRenderTargetView(target, &[0.0; 4], None) };
    }
}

fn target_view(
    desc: &D3D12_RESOURCE_DESC,
    level: u32,
    layers: &Range<u32>,
) -> Option<D3D12_RENDER_TARGET_VIEW_DESC> {
    let mut view = D3D12_RENDER_TARGET_VIEW_DESC {
        Format: DXGI_FORMAT(clear_format(desc.Format.0 as u32)? as i32),
        ..Default::default()
    };
    let (first, count) = (layers.start, layers.end - layers.start);
    match (desc.Dimension, desc.DepthOrArraySize > 1) {
        (D3D12_RESOURCE_DIMENSION_TEXTURE1D, false) => {
            view.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE1D;
            view.Anonymous.Texture1D = D3D12_TEX1D_RTV { MipSlice: level };
        }
        (D3D12_RESOURCE_DIMENSION_TEXTURE1D, true) => {
            view.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE1DARRAY;
            view.Anonymous.Texture1DArray = D3D12_TEX1D_ARRAY_RTV {
                MipSlice: level,
                FirstArraySlice: first,
                ArraySize: count,
            };
        }
        (D3D12_RESOURCE_DIMENSION_TEXTURE2D, false) => {
            view.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2D;
            view.Anonymous.Texture2D = D3D12_TEX2D_RTV {
                MipSlice: level,
                PlaneSlice: 0,
            };
        }
        (D3D12_RESOURCE_DIMENSION_TEXTURE2D, true) => {
            view.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2DARRAY;
            view.Anonymous.Texture2DArray = D3D12_TEX2D_ARRAY_RTV {
                MipSlice: level,
                FirstArraySlice: first,
                ArraySize: count,
                PlaneSlice: 0,
            };
        }
        (D3D12_RESOURCE_DIMENSION_TEXTURE3D, _) => {
            view.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE3D;
            view.Anonymous.Texture3D = D3D12_TEX3D_RTV {
                MipSlice: level,
                FirstWSlice: 0,
                WSize: u32::MAX,
            };
        }
        _ => return None,
    }
    Some(view)
}

const ZERO_BYTES: u64 = 8 << 20;

fn zero_buffer() -> Option<&'static ID3D12Resource> {
    static MADE: OnceLock<ID3D12Resource> = OnceLock::new();
    static REFUSED: AtomicU64 = AtomicU64::new(u64::MAX);
    if let Some(made) = MADE.get() {
        return Some(made);
    }
    let frame = crate::frame::current();
    if REFUSED.load(Relaxed) == frame {
        return None;
    }
    let Some(made) = crate::host::host()?.uav_buffer(crate::hostmem::Pool::Copies, ZERO_BYTES) else {
        REFUSED.store(frame, Relaxed);
        return None;
    };
    crate::host::name(&made, || "zeros for the alias pool's textures".to_owned());
    Some(MADE.get_or_init(|| made))
}

fn boxes(height: u32, depth: u32, pitch: u32) -> impl Iterator<Item = [u32; 4]> {
    let slice = u64::from(height) * u64::from(pitch);
    let (rows, slices) = if slice <= ZERO_BYTES {
        (height, (ZERO_BYTES / slice.max(1)).min(u64::from(depth)) as u32)
    } else {
        ((ZERO_BYTES / u64::from(pitch)) as u32, 1)
    };
    let (rows, slices) = (rows.max(1), slices.max(1));
    (0..depth).step_by(slices as usize).flat_map(move |z| {
        (0..height)
            .step_by(rows as usize)
            .map(move |y| [y, z, rows.min(height - y), slices.min(depth - z)])
    })
}

fn copy_zeros(host: &Host, list: &HostList, copy: &HostTexture, sub: [u32; 6]) {
    let (Some(pooled), Some(zeros)) = (copy.pooled(), zero_buffer()) else {
        return;
    };
    let [mips, slices, _] = copy.shape();
    let footprints = pooled.footprints.get_or_init(|| {
        let mut all = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); (mips * slices) as usize];
        // SAFETY: plain query for the exact subresource count of `pooled.desc`.
        unsafe {
            host.device.GetCopyableFootprints(
                &pooled.desc,
                0,
                mips * slices,
                0,
                Some(all.as_mut_ptr()),
                None,
                None,
                None,
            )
        };
        all.into_boxed_slice()
    });
    let (levels, layers) = levels_and_slices(mips, slices, sub);
    for index in layers.flat_map(|slice| levels.clone().map(move |mip| mip + slice * mips)) {
        let Some(whole) = footprints.get(index as usize).map(|f| f.Footprint) else {
            continue;
        };
        if whole.RowPitch == 0 || u64::from(whole.RowPitch) > ZERO_BYTES {
            continue;
        }
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: borrowed reference held on the list for its lifetime.
            pResource: unsafe { std::mem::transmute_copy(&copy.texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: index },
        };
        for [y, z, rows, depth] in boxes(whole.Height, whole.Depth, whole.RowPitch) {
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: `zero_buffer()` lives for the entire process.
                pResource: unsafe { std::mem::transmute_copy(zeros) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Height: rows,
                            Depth: depth,
                            ..whole
                        },
                    },
                },
            };
            // SAFETY: open command list holding `copy.texture` and static `zeros` buffer.
            unsafe { list.list.CopyTextureRegion(&to, 0, y, z, &from, None) };
            COPIED_BYTES.fetch_add(u64::from(whole.RowPitch) * u64::from(rows) * u64::from(depth), Relaxed);
        }
    }
}

static COPIED_BYTES: AtomicU64 = AtomicU64::new(0);
static FIRST_USES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

const TALLIED: u64 = 1 << 17;
const PLAYED: u64 = 1 << 19;

fn tally(fate: Fate) {
    static SEEN: [AtomicU64; FATES] = [const { AtomicU64::new(0) }; FATES];
    static ALL: AtomicU64 = AtomicU64::new(0);
    static SINCE: AtomicU64 = AtomicU64::new(0);
    if ALL.load(Relaxed) >= PLAYED + TALLIED {
        return;
    }
    let nth = ALL.fetch_add(1, Relaxed) + 1;
    if (TALLIED + 1..=PLAYED).contains(&nth) {
        return;
    }
    if nth == 1 || nth == PLAYED + 1 {
        for count in SEEN.iter().chain([&COPIED_BYTES]) {
            count.store(0, Relaxed);
        }
        SINCE.store(crate::frame::current(), Relaxed);
    }
    SEEN[fate as usize].fetch_add(1, Relaxed);
    if nth == 1 {
        tracing::info!(
            "alias pool: shared-memory discard zeroing active (RAFX_DISCARD_ZERO=0 disables)"
        );
    } else if nth == TALLIED || nth == PLAYED + TALLIED {
        let n = |f: Fate| SEEN[f as usize].load(Relaxed);
        tracing::info!(
            before = nth - TALLIED,
            frames = crate::frame::current().saturating_sub(SINCE.load(Relaxed)),
            cleared = n(Fate::Cleared),
            copied = n(Fate::Copied),
            copied_mb = COPIED_BYTES.load(Relaxed) >> 20,
            depth = n(Fate::Depth),
            samples = n(Fate::Samples),
            filled_next = n(Fate::Filled),
            in_parts = n(Fate::Parts),
            written_whole = n(Fate::Whole),
            other = n(Fate::Other),
            first_uses_discarded = FIRST_USES[0].load(Relaxed),
            first_uses_from_elsewhere = FIRST_USES[1].load(Relaxed),
            "alias pool: summary of {TALLIED} discards on shared-memory textures"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        ACCESS_COPY_SOURCE, ACCESS_SHADER_RESOURCE, ACCESS_UNORDERED_ACCESS, LAYOUT_COMMON,
        LAYOUT_GENERIC_READ, LAYOUT_SHADER_RESOURCE, SYNC_COMPUTE_SHADING, SYNC_PIXEL_SHADING,
        SYNC_SPLIT,
    };
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

    const NOTHING: (u32, u32) = (SYNC_NONE, ACCESS_NO_ACCESS);
    const DRAWN: (u32, u32) = (SYNC_RENDER_TARGET, ACCESS_RENDER_TARGET);
    const COPIED: (u32, u32) = (SYNC_COPY, ACCESS_COPY_DEST);
    const SHADERS_WRITE: (u32, u32) = (SYNC_COMPUTE_SHADING, ACCESS_UNORDERED_ACCESS);
    const SHADERS_READ: (u32, u32) = (SYNC_PIXEL_SHADING, ACCESS_SHADER_RESOURCE);
    const ANYTHING: (u32, u32) = (SYNC_ALL, ACCESS_COMMON);

    fn entry(texture: usize, layout: [u32; 2], before: (u32, u32), after: (u32, u32)) -> Texture {
        Texture {
            sync: [before.0, after.0],
            access: [before.1, after.1],
            layout,
            resource: texture as *mut core::ffi::c_void,
            sub: WHOLE,
            flags: if layout[0] == LAYOUT_UNDEFINED {
                BARRIER_FLAG_DISCARD
            } else {
                0
            },
        }
    }

    type Said = (usize, [u32; 2], [u32; 2], [u32; 2], [u32; 6], u32);

    fn said(barriers: &[Texture]) -> Vec<Said> {
        barriers
            .iter()
            .map(|t| (t.resource as usize, t.sync, t.access, t.layout, t.sub, t.flags))
            .collect()
    }

    fn planned(textures: &[Texture], picks: &[Pick]) -> [Vec<Said>; 3] {
        let mut zeros = Zeros {
            picks: picks.to_vec(),
            ..Zeros::default()
        };
        zeros.plan(textures);
        [said(&zeros.ahead), said(&zeros.to_copy), said(&zeros.behind)]
    }

    #[test]
    fn zeros_insert_after_discard_and_restore_final_layout() {
        let call = [
            entry(1, [LAYOUT_UNDEFINED, LAYOUT_GENERIC_READ], NOTHING, SHADERS_READ),
            entry(2, [LAYOUT_UNDEFINED, LAYOUT_UNORDERED_ACCESS], NOTHING, SHADERS_WRITE),
            entry(3, [LAYOUT_RENDER_TARGET, LAYOUT_GENERIC_READ], DRAWN, SHADERS_READ),
        ];
        let picks = [
            Pick { at: 0, last: 0, copied: false },
            Pick { at: 1, last: 1, copied: true },
        ];
        let [ahead, to_copy, behind] = planned(&call, &picks);
        let cleared = entry(1, [LAYOUT_UNDEFINED, LAYOUT_RENDER_TARGET], NOTHING, DRAWN);
        assert_eq!(ahead, said(&[cleared, call[1], call[2]]));
        let all = (SYNC_ALL, ACCESS_UNORDERED_ACCESS);
        assert_eq!(
            to_copy,
            said(&[entry(2, [LAYOUT_UNORDERED_ACCESS, LAYOUT_COPY_DEST], all, COPIED)])
        );
        let cleared = entry(1, [LAYOUT_RENDER_TARGET, LAYOUT_GENERIC_READ], DRAWN, SHADERS_READ);
        let copied = entry(2, [LAYOUT_COPY_DEST, LAYOUT_UNORDERED_ACCESS], COPIED, SHADERS_WRITE);
        assert_eq!(behind, said(&[cleared, copied]));
    }

    #[test]
    fn render_target_destination_stays_render_target() {
        let picks = [Pick { at: 0, last: 0, copied: false }];
        for after in [DRAWN, ANYTHING] {
            let call = [entry(1, [LAYOUT_UNDEFINED, LAYOUT_RENDER_TARGET], NOTHING, after)];
            assert_eq!(planned(&call, &picks), [said(&call), vec![], vec![]]);
        }
        let call = [entry(1, [LAYOUT_UNDEFINED, LAYOUT_RENDER_TARGET], NOTHING, NOTHING)];
        let [ahead, _, behind] = planned(&call, &picks);
        assert_eq!(
            ahead,
            said(&[entry(1, [LAYOUT_UNDEFINED, LAYOUT_RENDER_TARGET], NOTHING, ANYTHING)])
        );
        assert!(behind.is_empty());
    }

    #[test]
    fn repeated_texture_in_call_zeros_at_chain_end() {
        let call = [
            entry(1, [LAYOUT_UNDEFINED, LAYOUT_UNORDERED_ACCESS], NOTHING, SHADERS_WRITE),
            entry(2, [LAYOUT_RENDER_TARGET, LAYOUT_GENERIC_READ], DRAWN, SHADERS_READ),
            entry(1, [LAYOUT_UNORDERED_ACCESS, LAYOUT_GENERIC_READ], SHADERS_WRITE, NOTHING),
        ];
        assert_eq!(chain_end(&call, 0), Some(2));
        assert_eq!(chain_end(&call, 1), Some(1));
        let [ahead, _, behind] = planned(&call, &[Pick { at: 0, last: 2, copied: false }]);
        assert_eq!(ahead, said(&[entry(1, [LAYOUT_UNDEFINED, LAYOUT_RENDER_TARGET], NOTHING, DRAWN), call[1]]));
        assert_eq!(behind, said(&[entry(1, [LAYOUT_RENDER_TARGET, LAYOUT_GENERIC_READ], DRAWN, ANYTHING)]));

        let [ahead, to_copy, behind] = planned(&call, &[Pick { at: 0, last: 2, copied: true }]);
        let mut last = call[2];
        (last.sync[1], last.access[1]) = ANYTHING;
        assert_eq!(ahead, said(&[call[0], call[1], last]));
        assert_eq!(to_copy, said(&[entry(1, [LAYOUT_GENERIC_READ, LAYOUT_COPY_DEST], ANYTHING, COPIED)]));
        assert_eq!(behind, said(&[entry(1, [LAYOUT_COPY_DEST, LAYOUT_GENERIC_READ], COPIED, ANYTHING)]));
    }

    #[test]
    fn chain_end_skips_partial_or_split_sequences() {
        let taken = entry(1, [LAYOUT_UNDEFINED, LAYOUT_UNORDERED_ACCESS], NOTHING, SHADERS_WRITE);
        let gone = entry(1, [LAYOUT_UNORDERED_ACCESS, LAYOUT_UNDEFINED], SHADERS_WRITE, NOTHING);
        assert_eq!(chain_end(&[taken, gone], 0), None);
        let half = entry(1, [LAYOUT_UNORDERED_ACCESS, LAYOUT_GENERIC_READ], SHADERS_WRITE, (SYNC_SPLIT, ACCESS_SHADER_RESOURCE));
        assert_eq!(chain_end(&[taken, half], 0), None);
        let level = |mip: u32| Texture { sub: [mip, 1, 0, 1, 0, 1], ..taken };
        assert_eq!(chain_end(&[taken, level(1)], 0), None);
        let other = entry(2, gone.layout, SHADERS_WRITE, NOTHING);
        assert_eq!(chain_end(&[level(0), level(1), other], 1), Some(1));
    }

    fn desc(format: u32, flags: u32, samples: u32) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 64,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT(format as i32),
            SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAGS(flags as i32),
            ..Default::default()
        }
    }

    #[test]
    fn fate_classifies_targets_uavs_and_depth() {
        let (read, write) = (LAYOUT_GENERIC_READ, LAYOUT_UNORDERED_ACCESS);
        for (format, flags, samples, layout, compute, becomes) in [
            (28, TARGET, 1, read, false, Fate::Cleared),
            (49, TARGET, 1, LAYOUT_RENDER_TARGET, false, Fate::Cleared),
            (26, TARGET | UNORDERED, 1, write, false, Fate::Cleared),
            (26, TARGET | UNORDERED, 1, write, true, Fate::Copied),
            (26, UNORDERED, 1, write, false, Fate::Copied),
            (19, TARGET, 1, read, false, Fate::Copied),
            (28, TARGET, 1, LAYOUT_COPY_DEST, false, Fate::Filled),
            (28, TARGET, 1, LAYOUT_RESOLVE_DEST, false, Fate::Filled),
            (28, TARGET, 4, read, false, Fate::Samples),
            (40, DEPTH | UNORDERED, 1, read, false, Fate::Depth),
            (28, 0, 1, read, false, Fate::Other),
        ] {
            assert_eq!(fate(&desc(format, flags, samples), layout, compute), becomes);
        }
    }

    #[test]
    fn boxes_tile_within_zero_buffer_budget() {
        for (height, depth, pitch) in [(2160, 1, 30720), (80, 68, 768), (1, 1, 256), (4096, 3, 65536)] {
            let mut filled = vec![0; (height * depth) as usize];
            for [y, z, rows, slices] in boxes(height, depth, pitch) {
                assert!(u64::from(rows) * u64::from(slices) * u64::from(pitch) <= ZERO_BYTES);
                for slice in z..z + slices {
                    for row in y..y + rows {
                        filled[(slice * height + row) as usize] += 1;
                    }
                }
            }
            assert!(filled.iter().all(|&n| n == 1));
        }
    }

    #[test]
    fn subresource_ranges_decode_correctly() {
        let named = |sub| levels_and_slices(4, 3, sub);
        assert_eq!(named(WHOLE), (0..4, 0..3));
        assert_eq!(named([6, 0, 0, 0, 0, 0]), (2..3, 1..2));
        assert_eq!(named([1, 2, 2, 1, 0, 1]), (1..3, 2..3));
        assert_eq!(named([1, u32::MAX, 0, u32::MAX, 0, 1]), (1..4, 0..3));
        assert!(named([12, 0, 0, 0, 0, 0]).1.is_empty());
        assert!(named([0, 1, 0, 1, 1, 1]).1.is_empty());
        assert_eq!(subresource_bits([4, 3, 1], WHOLE), Some(0xfff));
        assert_eq!(subresource_bits([4, 3, 1], [1, 2, 2, 1, 0, 1]), Some(0b0110 << 8));
        assert_eq!(subresource_bits([1, 1, 2], [0, 1, 0, 1, 1, 1]), Some(0b10));
        assert_eq!(subresource_bits([16, 4, 1], WHOLE), Some(u64::MAX));
        assert_eq!(subresource_bits([13, 6, 1], WHOLE), None);
    }

    #[test]
    fn only_discarded_transitions_out_of_undefined_enqueue_zeros() {
        let taken = [LAYOUT_UNDEFINED, LAYOUT_SHADER_RESOURCE];
        let noted = |layout, flags| {
            let mut zeros = Zeros::default();
            zeros.note(&Pooled::new(desc(28, UNORDERED, 1), [1, 1, 1], 28), 5, layout, flags);
            assert!(zeros.first_uses.is_empty());
            zeros.discarded
        };
        assert_eq!(noted(taken, BARRIER_FLAG_DISCARD), [5]);
        assert!(noted(taken, 0).is_empty());
        assert!(noted([LAYOUT_SHADER_RESOURCE, LAYOUT_UNDEFINED], BARRIER_FLAG_DISCARD).is_empty());
    }

    #[test]
    fn volume_and_array_kinds_preserve_dimensions() {
        let mut volume = desc(26, UNORDERED, 1);
        volume.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE3D;
        volume.DepthOrArraySize = 13;
        let mut array = desc(28, UNORDERED, 1);
        array.DepthOrArraySize = 6;
        for (d, shape, rest) in [(volume, [2, 1, 1], [13, 2, 1]), (array, [1, 6, 1], [1, 1, 6])] {
            let kind = Pooled::new(d, shape, 86).kind;
            assert_eq!((kind.format, kind.size, kind.rest), (86, [64, 64], rest));
        }
        let _ = (ACCESS_COPY_SOURCE, ACCESS_SHADER_RESOURCE, LAYOUT_COMMON, LAYOUT_SHADER_RESOURCE);
    }
}
