//! Trims cold NVIDIA DXCache mappings from the Windows working set.

use std::sync::{Condvar, Mutex, Once};
use std::time::{Duration, Instant};

/// Looks in non-adaptive modes (`report` and explicit numeric intervals).
const LOOKS: u32 = 5;
const INITIAL_TRIM_DELAY_SECS: u64 = 4;
const BURST_TRIM_SECS: u64 = 8;
const STEADY_TRIM_SECS: u64 = 60;
const BURST_WINDOW_SECS: u64 = 75;
/// Re-trim already-seen DXCache mappings when free physical RAM falls under 6 GiB
/// so newly faulted pages in existing `.nvph` views are evicted promptly.
const RETRIM_PHYS_THRESHOLD_BYTES: u64 = 6 << 30;
const PIECE: usize = 64 << 20;
const PAGE: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Config {
    every_secs: u64,
    trim: bool,
    adaptive: bool,
}

static WAKE: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

/// Whether free physical RAM is low enough to re-trim all DXCache views.
fn low_ram_retrim_needed() -> bool {
    crate::host::available_physical_ram().is_some_and(|phys| phys < RETRIM_PHYS_THRESHOLD_BYTES)
}

fn parse_switch(raw: Option<&str>) -> Option<Config> {
    let v = raw.unwrap_or("1").trim();
    match v {
        "report" => Some(Config { every_secs: 60, trim: false, adaptive: false }),
        "1" => Some(Config {
            every_secs: INITIAL_TRIM_DELAY_SECS,
            trim: true,
            adaptive: true,
        }),
        s => s
            .parse::<u64>()
            .ok()
            .filter(|&n| n >= 2)
            .map(|n| Config { every_secs: n, trim: true, adaptive: false }),
    }
}

/// Seconds between looks and whether views are taken out; `None` off.
fn switch() -> Option<Config> {
    let v = std::env::var("RAFX_DRIVER_CACHE_TRIM").ok();
    parse_switch(v.as_deref())
}

/// Whether a mapped file is the driver's shader cache, by its path as the
/// system gives it (`\Device\HarddiskVolumeN\...\NVIDIA\DXCache\x.nvph`).
fn is_driver_cache(path: &str) -> bool {
    path.to_ascii_lowercase().contains("\\nvidia\\dxcache\\")
}

/// Called from periodic host maintenance or pipeline workers. Scans and trims
/// on its own background worker.
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let Some(cfg) = switch() else {
            return;
        };
        if let Err(error) = std::thread::Builder::new()
            .name("rafx-driver-cache".into())
            .spawn(move || run(cfg))
        {
            tracing::warn!(%error, "could not start the driver cache trimmer");
        }
    });
}

/// Wakes the DXCache trimmer immediately when pipeline memory headroom is tight.
pub(crate) fn wake() {
    start();
    let (lock, cond) = &WAKE;
    let mut seq = lock.lock().unwrap_or_else(|e| e.into_inner());
    *seq = seq.wrapping_add(1);
    cond.notify_all();
}

#[derive(Clone, PartialEq, Eq)]
struct CacheView {
    base: usize,
    len: usize,
    path: String,
}

fn wait_for_next_look(last_seq: &mut u64, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let (lock, cond) = &WAKE;
    let mut seq = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if *seq != *last_seq {
            *last_seq = *seq;
            return true;
        }
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return false;
        };
        if left.is_zero() {
            return false;
        }
        seq = cond.wait_timeout(seq, left).unwrap_or_else(|e| e.into_inner()).0;
    }
}

fn next_interval_secs(cfg: Config, elapsed_secs: u64, low_ram: bool) -> u64 {
    if !cfg.adaptive {
        return cfg.every_secs;
    }
    if low_ram || elapsed_secs < BURST_WINDOW_SECS || crate::pipeline::bulk_building() {
        BURST_TRIM_SECS
    } else {
        STEADY_TRIM_SECS
    }
}

fn should_retrim_all(cfg: Config, low_ram: bool) -> bool {
    cfg.trim && (low_ram || (cfg.adaptive && crate::pipeline::bulk_building()))
}

fn run(cfg: Config) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_IDLE,
    };
    // SAFETY: sets the priority of this background maintenance worker to IDLE
    // so VirtualQuery / VirtualUnlock address-space walks never preempt title
    // or D3D12 threads on 6C/12T CPUs.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE);
    }
    let started = Instant::now();
    let mut done: Vec<CacheView> = Vec::new();
    let mut look: u32 = 0;
    let mut wait_secs = cfg.every_secs;
    let mut wake_seq = {
        let (lock, _) = &WAKE;
        *lock.lock().unwrap_or_else(|e| e.into_inner())
    };
    loop {
        if !cfg.adaptive && look >= LOOKS {
            break;
        }
        let woken = wait_for_next_look(&mut wake_seq, Duration::from_secs(wait_secs));
        look = look.saturating_add(1);
        let t0 = Instant::now();
        let views = find();
        done.retain(|view| views.contains(view));
        let mapped: u64 = views.iter().map(|v| v.len as u64).sum();
        let low_ram = low_ram_retrim_needed();
        let retrim_all = should_retrim_all(cfg, low_ram);
        let fresh: Vec<_> = views.iter().filter(|v| !done.contains(v)).collect();
        let targets: Vec<_> = if retrim_all { views.iter().collect() } else { fresh.clone() };
        // `resident()` issues hundreds of `K32QueryWorkingSetEx` syscalls across
        // gigabytes of DXCache mappings, holding the process working-set lock
        // for ~15-19 seconds per look. Only query working-set residency in
        // diagnostic `report` mode where no trimming occurs.
        let back: u64 = if !cfg.trim {
            done.iter().map(|v| resident(v.base, v.len)).sum()
        } else {
            0
        };
        let before: u64 = if !cfg.trim {
            fresh.iter().map(|v| resident(v.base, v.len)).sum()
        } else {
            0
        };
        let mut skipped = 0;
        if cfg.trim && !targets.is_empty() {
            for &view in &targets {
                let missed = take_out(view);
                skipped += missed;
                if missed == 0 && !done.contains(view) {
                    done.push(view.clone());
                }
            }
        }
        let mb = |b: u64| b >> 20;
        let has_work = !targets.is_empty();
        if !cfg.adaptive || look <= LOOKS || has_work || woken || low_ram {
            let total_looks = if cfg.adaptive { "adaptive".to_owned() } else { LOOKS.to_string() };
            tracing::info!(
                "driver shader cache (RAFX_DRIVER_CACHE_TRIM), look {look} of {total_looks}: {} views of {} MB mapped; \
                 new views {} ({} trimmed){}; pieces skipped as the range was no longer that view {} (must be 0); {} ms",
                views.len(),
                mb(mapped),
                fresh.len(),
                targets.len(),
                if cfg.trim {
                    if targets.is_empty() {
                        " already trimmed".to_owned()
                    } else if retrim_all && fresh.is_empty() {
                        " re-trimmed from working set".to_owned()
                    } else {
                        " trimmed from working set".to_owned()
                    }
                } else {
                    format!(
                        " with {} MB in the working set (report: left in); earlier views {} MB resident",
                        mb(before),
                        mb(back),
                    )
                },
                skipped,
                t0.elapsed().as_millis(),
            );
        }
        wait_secs = next_interval_secs(cfg, started.elapsed().as_secs(), low_ram);
    }
}

fn query(at: usize) -> Option<windows_sys::Win32::System::Memory::MEMORY_BASIC_INFORMATION> {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    // SAFETY: plain data filled in by the query.
    let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    (unsafe { VirtualQuery(at as *const _, &mut m, size_of_val(&m)) } != 0).then_some(m)
}

fn mapped_path(at: usize) -> Option<String> {
    use windows_sys::Win32::System::ProcessStatus::K32GetMappedFileNameW;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut name = [0u16; 1024];
    // SAFETY: queries a mapping in this process and writes at most name.len() words.
    let n = unsafe {
        K32GetMappedFileNameW(
            GetCurrentProcess(),
            at as *const _,
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    (n > 0 && (n as usize) < name.len()).then(|| String::from_utf16_lossy(&name[..n as usize]))
}

/// Jumps to the end of the contiguous allocation sharing `alloc_base` starting
/// at `from` in O(log N) `VirtualQuery` calls via galloping + binary search.
/// Avoids walking tens of thousands of 4KB/64KB sub-regions inside fragmented
/// `MEM_PRIVATE` game arenas or 16 GB DXCache `MEM_MAPPED` views (cut `find()`
/// from ~80,000 ms / 35% kernel CPU down to <50 ms).
fn skip_allocation(alloc_base: usize, from: usize) -> usize {
    let mut lo = from;
    let mut step = 64usize << 10; // start at 64 KiB
    let mut hi: Option<usize> = None;
    while let Some(probe) = lo.checked_add(step) {
        if let Some(m) = query(probe)
            && m.AllocationBase as usize == alloc_base
        {
            lo = (m.BaseAddress as usize).saturating_add(m.RegionSize);
            step = step.saturating_mul(2).min(1usize << 30);
        } else {
            hi = Some(probe);
            break;
        }
    }
    let Some(mut hi) = hi else {
        return lo;
    };
    while lo < hi {
        let mid = lo + ((hi - lo) / 2);
        let aligned = mid & !(PAGE - 1);
        if aligned <= lo {
            if let Some(m) = query(lo)
                && m.AllocationBase as usize == alloc_base
            {
                lo = (m.BaseAddress as usize).saturating_add(m.RegionSize);
            }
            break;
        }
        if let Some(m) = query(aligned)
            && m.AllocationBase as usize == alloc_base
        {
            lo = (m.BaseAddress as usize).saturating_add(m.RegionSize);
        } else {
            hi = aligned;
        }
    }
    lo
}

/// The views of the driver's shader cache in the process.
fn find() -> Vec<CacheView> {
    use windows_sys::Win32::System::Memory::MEM_MAPPED;
    const MIN_CACHE_REGION: usize = 4 << 20;
    let mut views = Vec::new();
    let mut at = 0usize;
    let mut steps = 0u32;
    while let Some(m) = query(at) {
        let base = m.BaseAddress as usize;
        let mut next = base.checked_add(m.RegionSize);
        if m.Type == MEM_MAPPED {
            // One entry per view: its first region (a view's regions share its allocation base).
            // Compute the full view span in O(log N) before invoking `K32GetMappedFileNameW`
            // (kernel path lookup), so even if a large DXCache view's first page has a distinct
            // protection (<4 MiB first region) we still detect the full multi-GB view.
            let alloc = m.AllocationBase as usize;
            if alloc == base {
                let len = view_len(base);
                if len >= MIN_CACHE_REGION
                    && let Some(path) = mapped_path(base).filter(|p| is_driver_cache(p))
                {
                    views.push(CacheView { base, len, path });
                }
                if len > 0 {
                    next = base.checked_add(len);
                }
            } else if alloc != 0 {
                let end = skip_allocation(alloc, base.saturating_add(m.RegionSize));
                if end > base {
                    next = Some(end);
                }
            }
        } else if !m.AllocationBase.is_null() {
            // Skip entire MEM_PRIVATE / MEM_IMAGE reservations in O(log N) instead
            // of stepping through every 4KB/64KB guarded sub-region of game memory.
            let end = skip_allocation(m.AllocationBase as usize, base.saturating_add(m.RegionSize));
            if end > base {
                next = Some(end);
            }
        }
        steps = steps.wrapping_add(1);
        if steps.is_multiple_of(128) {
            std::thread::sleep(Duration::from_millis(1));
        }
        match next {
            Some(n) if n > at => at = n,
            _ => break,
        }
    }
    views
}

/// The length of the view at `base`: its regions while they share it as
/// their allocation base (O(log N) via [`skip_allocation`]).
fn view_len(base: usize) -> usize {
    let Some(m) = query(base) else {
        return 0;
    };
    if m.AllocationBase as usize != base {
        return 0;
    }
    let end = skip_allocation(base, (m.BaseAddress as usize).saturating_add(m.RegionSize));
    end.saturating_sub(base)
}

/// Whether `at` still lies in a mapped view whose allocation base is `base`.
fn still_view(base: usize, at: usize) -> bool {
    query(at).is_some_and(|m| {
        m.Type == windows_sys::Win32::System::Memory::MEM_MAPPED
            && m.AllocationBase as usize == base
    })
}

/// Bytes of `[base, base + len)` in the working set, by `QueryWorkingSetEx`
/// a piece at a time with a 1 ms pause between.
fn resident(base: usize, len: usize) -> u64 {
    use windows_sys::Win32::System::ProcessStatus::K32QueryWorkingSetEx;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut q: Vec<[usize; 2]> = Vec::with_capacity(PIECE / PAGE);
    let mut pages = 0u64;
    let mut at = base;
    while at < base + len {
        let n = PIECE.min(base + len - at);
        q.clear();
        q.extend((0..n / PAGE).map(|i| [at + i * PAGE, 0]));
        // SAFETY: our own process; `q` holds that many entries of two words
        // (address, attributes), as the call's structure is laid out.
        if unsafe {
            K32QueryWorkingSetEx(
                GetCurrentProcess(),
                q.as_mut_ptr().cast(),
                size_of_val(&q[..]) as u32,
            )
        } != 0
        {
            pages += q.iter().filter(|e| e[1] & 1 != 0).count() as u64;
        }
        at += n;
        std::thread::sleep(Duration::from_millis(1));
    }
    pages * PAGE as u64
}

/// Takes `[base, base + len)` out of the working set, [`PIECE`] bytes at a
/// time with 2 ms between, each piece only while the range is still that
/// view. Returns the pieces skipped (must be 0).
fn take_out(view: &CacheView) -> u64 {
    use windows_sys::Win32::System::Memory::VirtualUnlock;
    let mut at = view.base;
    let end = view.base + view.len;
    let mut skipped = 0;
    while at < end {
        let n = PIECE.min(end - at);
        if !still_view(view.base, at)
            || !still_view(view.base, at + n - 1)
            || mapped_path(at).as_deref() != Some(view.path.as_str())
        {
            skipped += (end - at).div_ceil(PIECE) as u64;
            break;
        }
        // SAFETY: a view of the process's own, checked just above; on memory
        // that is not locked the call fails with ERROR_NOT_LOCKED and has
        // taken the pages out of the working set.
        unsafe { VirtualUnlock(at as *const _, n) };
        at += n;
        std::thread::sleep(Duration::from_millis(2));
    }
    skipped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_driver_cache() {
        assert!(is_driver_cache(
            r"\Device\HarddiskVolume3\Users\x\AppData\Local\NVIDIA\DXCache\408da91c99a368bd.nvph"
        ));
        assert!(is_driver_cache(
            r"\Device\HarddiskVolume3\Users\x\AppData\Local\NVIDIA\DxCache\0002a91c.nvph"
        ));
        assert!(!is_driver_cache(
            r"\Device\HarddiskVolume3\Users\x\AppData\Local\D3DSCache\31ef\a.dxcache-shm"
        ));
    }

    #[test]
    fn adaptive_switch_and_retrim_policy() {
        let default_cfg = parse_switch(None).unwrap();
        assert_eq!(default_cfg, Config {
            every_secs: INITIAL_TRIM_DELAY_SECS,
            trim: true,
            adaptive: true,
        });
        assert_eq!(
            parse_switch(Some("report")).unwrap(),
            Config { every_secs: 60, trim: false, adaptive: false }
        );
        assert_eq!(
            parse_switch(Some("15")).unwrap(),
            Config { every_secs: 15, trim: true, adaptive: false }
        );
        assert_eq!(parse_switch(Some("0")), None);

        assert_eq!(next_interval_secs(default_cfg, 10, false), BURST_TRIM_SECS);
        assert_eq!(next_interval_secs(default_cfg, BURST_WINDOW_SECS + 5, false), STEADY_TRIM_SECS);
        assert_eq!(next_interval_secs(default_cfg, BURST_WINDOW_SECS + 5, true), BURST_TRIM_SECS);

        assert!(!should_retrim_all(
            Config { every_secs: 60, trim: false, adaptive: false },
            true,
        ));
        assert!(should_retrim_all(default_cfg, true));
    }
}
