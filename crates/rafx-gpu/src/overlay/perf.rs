//! Live F9 performance telemetry sampler, bottleneck classifier, and background
//! raster feed for [`super::ui::PerfView`].

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::ui::{Limiter, Notice, PerfSize, PerfView, Pool, Vram};

const GRAPH_SAMPLES: usize = 120;
const RATE_OVER_MS: f32 = 800.0;
const MINUTE_WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Off,
    Simple,
    Stats,
    Detailed,
}

impl Size {
    pub fn of(toggles: u32) -> Self {
        match toggles % 4 {
            0 => Self::Off,
            1 => Self::Simple,
            2 => Self::Stats,
            _ => Self::Detailed,
        }
    }

    pub fn from_env() -> u32 {
        let raw = std::env::var("RAFX_PERF_OVERLAY").unwrap_or_default();
        match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "mini" | "simple" => 1,
            "stats" | "medium" | "graph" => 2,
            "on" | "full" | "detailed" | "all" => 3,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertMode {
    Off = 0,
    Auto = 1,
    Always = 2,
}

impl AlertMode {
    pub fn from_env() -> Self {
        match std::env::var("RAFX_PERF_ALERTS")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "off" | "0" | "false" => Self::Off,
            "always" | "2" => Self::Always,
            _ => Self::Auto,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::Off,
            2 => Self::Always,
            _ => Self::Auto,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

static TOGGLES: AtomicU32 = AtomicU32::new(u32::MAX);
static ALERT_MODE: AtomicU8 = AtomicU8::new(u8::MAX);
static PRESENTED_TOTAL: AtomicU64 = AtomicU64::new(0);
static LAST_SECOND: Mutex<Option<(Option<f64>, Option<String>, f64)>> = Mutex::new(None);
static WORKER_STARTED: AtomicBool = AtomicBool::new(false);
static WORKER_WAKE: OnceLock<(Mutex<u64>, Condvar)> = OnceLock::new();

fn wake_pair() -> &'static (Mutex<u64>, Condvar) {
    WORKER_WAKE.get_or_init(|| (Mutex::new(0), Condvar::new()))
}

fn ensure_init() -> u32 {
    let cur = TOGGLES.load(Ordering::Relaxed);
    if cur == u32::MAX {
        let initial = Size::from_env();
        let _ = TOGGLES.compare_exchange(u32::MAX, initial, Ordering::SeqCst, Ordering::Relaxed);
        if ALERT_MODE.load(Ordering::Relaxed) == u8::MAX {
            ALERT_MODE.store(AlertMode::from_env() as u8, Ordering::Relaxed);
        }
        return TOGGLES.load(Ordering::Relaxed);
    }
    cur
}

pub fn size() -> Size {
    Size::of(ensure_init())
}

pub fn alerts() -> AlertMode {
    let v = ALERT_MODE.load(Ordering::Relaxed);
    if v == u8::MAX {
        let mode = AlertMode::from_env();
        ALERT_MODE.store(mode as u8, Ordering::Relaxed);
        mode
    } else {
        AlertMode::from_index(v as usize)
    }
}

pub fn set_alerts(mode: AlertMode) {
    ensure_init();
    ALERT_MODE.store(mode as u8, Ordering::Relaxed);
    wake_worker();
}

/// Cycles F9 overlay density: Off -> Simple -> Stats -> Detailed -> Off.
pub fn toggle() {
    ensure_worker();
    let cur = ensure_init();
    let next = (cur + 1) % 4;
    TOGGLES.store(next, Ordering::Relaxed);
    if Size::of(next) == Size::Off {
        super::hide_corner();
    } else {
        wake_worker();
    }
}

pub(crate) fn presented() {
    PRESENTED_TOTAL.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn presented_more(n: u64) {
    PRESENTED_TOTAL.fetch_add(n, Ordering::Relaxed);
}

pub(crate) fn second(busy_percent: f64, copied_mb: f64) {
    ensure_worker();
    let mut g = LAST_SECOND.lock().unwrap_or_else(|e| e.into_inner());
    *g = Some((Some(busy_percent), None, copied_mb));
    drop(g);
    wake_worker();
}

pub(crate) fn frame() {
    ensure_worker();
    let now = Instant::now();
    let presented = PRESENTED_TOTAL.load(Ordering::Relaxed);
    let mut guard = sampler_lock();
    let sampler = guard.get_or_insert_with(Sampler::new);
    sampler.record_frame(now, presented);
    let should_wake = sampler.should_emit(now);
    drop(guard);
    if should_wake || alerts() != AlertMode::Off {
        wake_worker();
    }
}

fn wake_worker() {
    let (lock, cv) = wake_pair();
    if let Ok(mut seq) = lock.lock() {
        *seq = seq.wrapping_add(1);
        cv.notify_one();
    }
}

fn ensure_worker() {
    ensure_init();
    if WORKER_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("rafx-perf-overlay".into())
        .spawn(|| {
            let (lock, cv) = wake_pair();
            let mut seen = 0u64;
            loop {
                let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                while *g == seen {
                    let (next, _) = cv.wait_timeout(g, Duration::from_millis(250)).unwrap_or_else(|e| e.into_inner());
                    g = next;
                    if *g == seen && Size::of(ensure_init()) == Size::Off && alerts() == AlertMode::Off {
                        continue;
                    }
                    break;
                }
                seen = *g;
                drop(g);
                emit_snapshot();
            }
        });
}

fn sampler_lock() -> MutexGuard<'static, Option<Sampler>> {
    static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);
    SAMPLER.lock().unwrap_or_else(|e| e.into_inner())
}

struct Sampler {
    last_frame: Option<Instant>,
    times: VecDeque<f32>,
    minute: VecDeque<(Instant, f32)>,
    presents: VecDeque<(Instant, u64)>,
    last_emit: Option<Instant>,
}

impl Sampler {
    fn new() -> Self {
        Self {
            last_frame: None,
            times: VecDeque::with_capacity(GRAPH_SAMPLES),
            minute: VecDeque::with_capacity(4096),
            presents: VecDeque::with_capacity(64),
            last_emit: None,
        }
    }

    fn record_frame(&mut self, now: Instant, presented_count: u64) {
        if let Some(prev) = self.last_frame.replace(now) {
            let ms = (now - prev).as_secs_f32() * 1000.0;
            if ms.is_finite() && ms > 0.0 && ms < 5000.0 {
                if self.times.len() >= GRAPH_SAMPLES {
                    self.times.pop_front();
                }
                self.times.push_back(ms);
                self.minute.push_back((now, ms));
            }
        }
        while let Some(&(t, _)) = self.minute.front() {
            if now.duration_since(t) > MINUTE_WINDOW {
                self.minute.pop_front();
            } else {
                break;
            }
        }
        self.presents.push_back((now, presented_count));
        while let Some(&(t, _)) = self.presents.front() {
            if now.duration_since(t) > Duration::from_secs(2) && self.presents.len() > 2 {
                self.presents.pop_front();
            } else {
                break;
            }
        }
    }

    fn should_emit(&mut self, now: Instant) -> bool {
        if Size::of(ensure_init()) == Size::Off {
            return false;
        }
        if self.last_emit.is_none_or(|t| now.duration_since(t) >= Duration::from_millis(220)) {
            self.last_emit = Some(now);
            true
        } else {
            false
        }
    }
}

fn frame_lows(samples: &[f32]) -> Option<(f32, f32)> {
    if samples.len() < 20 {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a)); // slowest frames first
    let i1 = ((sorted.len() as f32 * 0.01).ceil() as usize).clamp(1, sorted.len()) - 1;
    let i01 = ((sorted.len() as f32 * 0.001).ceil() as usize).clamp(1, sorted.len()) - 1;
    Some((1000.0 / sorted[i1].max(0.1), 1000.0 / sorted[i01].max(0.1)))
}

fn emit_snapshot() {
    let sz = size();
    let alert_mode = alerts();
    if sz == Size::Off && alert_mode == AlertMode::Off {
        return;
    }

    let (times, minute_ms, presents_pair) = {
        let mut guard = sampler_lock();
        let s = guard.get_or_insert_with(Sampler::new);
        let times: Vec<f32> = s.times.iter().copied().collect();
        let minute_ms: Vec<f32> = s.minute.iter().map(|&(_, ms)| ms).collect();
        let pair = match (s.presents.front(), s.presents.back()) {
            (Some(&a), Some(&b)) if b.0 > a.0 => Some((a, b)),
            _ => None,
        };
        (times, minute_ms, pair)
    };

    let (mut n, mut sum) = (0u32, 0.0f32);
    for &ms in times.iter().rev() {
        if sum >= RATE_OVER_MS {
            break;
        }
        n += 1;
        sum += ms;
    }
    let fps = (n > 0 && sum > 0.0).then(|| n as f32 * 1000.0 / sum);
    let frame_ms = (n > 0 && sum > 0.0).then(|| sum / n as f32);

    let each = crate::dlssfg::generated_each();
    let xess = crate::xefg::status().map(|(_, shown)| shown);
    let shown_fps = match presents_pair {
        Some(((t0, c0), (t1, c1))) if (each > 0 || xess.is_some()) && c1 > c0 => {
            let rate = (c1 - c0) as f32 / t1.duration_since(t0).as_secs_f32().max(0.001);
            Some(match xess {
                Some(mult) => rate * mult as f32,
                None => rate,
            })
        }
        _ => None,
    };

    let (low1, low01) = frame_lows(&minute_ms).map_or((None, None), |(l1, l01)| (Some(l1), Some(l01)));
    let longest_ms = times.iter().copied().fold(0.0f32, f32::max);
    let mut sorted = times.clone();
    sorted.sort_by(f32::total_cmp);
    let median_ms = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let hitches = if median_ms > 0.0 {
        times.iter().filter(|&&ms| ms >= (median_ms * 1.5).max(8.0)).count() as u32
    } else {
        0
    };

    let vram = super::vram_snapshot();
    let account = crate::hostmem::now();
    let host_pools: Vec<Pool> = account
        .largest(crate::hostmem::Place::Pc)
        .into_iter()
        .map(|(pool, bytes)| Pool {
            name: pool.name(),
            bytes,
            color: super::pool_color(pool),
        })
        .collect();
    let pipelines = crate::pipeline::host_counts();

    let (gpu_busy, clock_line, copy_mb) = LAST_SECOND
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or((None, None, 0.0));

    let limiter = classify_limiter(&vram, &pipelines, hitches, longest_ms);

    match (alert_mode, &limiter) {
        (AlertMode::Always, Some(lim)) | (AlertMode::Auto, Some(lim)) if lim.critical || alert_mode == AlertMode::Always => {
            super::set_perf_alert(Some(Notice::Alert { limiter: lim.clone() }));
        }
        (AlertMode::Off, _) | (_, None) => super::set_perf_alert(None),
        _ => super::set_perf_alert(None),
    }

    if sz == Size::Off {
        super::hide_corner();
        return;
    }

    let perf_size = match sz {
        Size::Off => return,
        Size::Simple => PerfSize::Simple,
        Size::Stats => PerfSize::Stats,
        Size::Detailed => PerfSize::Detailed,
    };

    super::show_corner_view(PerfView {
        size: perf_size,
        fps,
        shown_fps,
        frame_ms,
        low_1pct_fps: low1,
        low_01pct_fps: low01,
        longest_ms,
        median_ms,
        frame_times: times,
        hitches,
        gpu_busy,
        copy_mb,
        clock_line,
        ram_bytes: crate::host::private_resident(),
        vram,
        host_pools,
        pipelines,
        limiter,
    });
}

fn classify_limiter(
    vram: &Option<Vram>,
    pipelines: &[u64; 4],
    hitches: u32,
    longest_ms: f32,
) -> Option<Limiter> {
    if let Some(v) = vram
        && v.over
    {
        return Some(Limiter {
            reason: "VRAM over budget",
            detail: format!(
                "{} used against {} budget - lower Texture detail or Stream budget (hide alert: F10 Perf alerts)",
                super::ui::format_bytes(v.used),
                super::ui::format_bytes(v.budget)
            ),
            critical: true,
        });
    }
    if pipelines[2] > 0 || pipelines[3] > 0 {
        return Some(Limiter {
            reason: "Compiling shaders",
            detail: format!("{} compiling, {} waiting", pipelines[2], pipelines[3]),
            critical: false,
        });
    }
    if hitches >= 4 && longest_ms >= 55.0 {
        return Some(Limiter {
            reason: "Frame-time spikes",
            detail: format!("{hitches} hitches (max {longest_ms:.0} ms)"),
            critical: false,
        });
    }
    None
}
