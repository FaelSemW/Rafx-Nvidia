//! Persistent real-session playtime and session statistics (`stats.json`)
//! written next to `<data>/<TITLE_ID>/settings.ini`.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const FILE: &str = "stats.json";
const HEARTBEAT_SECS: u64 = 30;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayStats {
    pub total_playtime_secs: u64,
    pub last_session_secs: u64,
    pub sessions: u64,
    pub last_played_unix: u64,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn storage_path() -> PathBuf {
    crate::runtime::title().settings_file().with_file_name(FILE)
}

pub fn serialize_json(stats: &PlayStats) -> String {
    format!(
        "{{\n  \"version\": 1,\n  \"total_playtime_secs\": {},\n  \"last_session_secs\": {},\n  \"sessions\": {},\n  \"last_played_unix\": {}\n}}\n",
        stats.total_playtime_secs,
        stats.last_session_secs,
        stats.sessions,
        stats.last_played_unix
    )
}

pub fn parse_json(text: &str) -> PlayStats {
    PlayStats {
        total_playtime_secs: parse_u64(text, "total_playtime_secs").unwrap_or(0),
        last_session_secs: parse_u64(text, "last_session_secs").unwrap_or(0),
        sessions: parse_u64(text, "sessions").unwrap_or(0),
        last_played_unix: parse_u64(text, "last_played_unix").unwrap_or(0),
    }
}

fn parse_u64(text: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let rest = text.split_once(&needle)?.1.trim_start().strip_prefix(':')?.trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn write_atomic(path: &PathBuf, stats: &PlayStats) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.new");
    if let Err(e) = std::fs::write(&tmp, serialize_json(stats)).and_then(|()| std::fs::rename(&tmp, path)) {
        tracing::warn!(error = %e, path = %path.display(), "stats: failed to write playtime");
    }
}

struct SharedState {
    stop: bool,
    started: Instant,
    flushed_secs: u64,
    session_secs: u64,
    base_total_secs: u64,
    sessions: u64,
    path: PathBuf,
}

impl SharedState {
    fn flush_now(&mut self) {
        let elapsed = self.started.elapsed().as_secs();
        let delta = elapsed.saturating_sub(self.flushed_secs);
        self.flushed_secs = elapsed;
        self.session_secs += delta;
        let snapshot = PlayStats {
            total_playtime_secs: self.base_total_secs + self.session_secs,
            last_session_secs: self.session_secs,
            sessions: self.sessions,
            last_played_unix: unix_now(),
        };
        write_atomic(&self.path, &snapshot);
    }
}

/// Active playtime recorder for `rafx run --execute`. Writes checkpoints every 30 s
/// and flushes exact remaining seconds on normal exit or unwind.
pub struct PlaytimeTracker {
    pair: Arc<(Mutex<SharedState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl PlaytimeTracker {
    pub fn start() -> Self {
        let path = storage_path();
        let mut initial = std::fs::read_to_string(&path)
            .map(|t| parse_json(&t))
            .unwrap_or_default();
        initial.sessions += 1;
        initial.last_session_secs = 0;
        initial.last_played_unix = unix_now();
        write_atomic(&path, &initial);

        let pair = Arc::new((
            Mutex::new(SharedState {
                stop: false,
                started: Instant::now(),
                flushed_secs: 0,
                session_secs: 0,
                base_total_secs: initial.total_playtime_secs,
                sessions: initial.sessions,
                path,
            }),
            Condvar::new(),
        ));
        let worker_pair = Arc::clone(&pair);
        let worker = std::thread::Builder::new()
            .name("rafx-playtime".into())
            .spawn(move || {
                let (lock, cv) = &*worker_pair;
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !guard.stop {
                    let (next, _) = cv
                        .wait_timeout(guard, Duration::from_secs(HEARTBEAT_SECS))
                        .unwrap_or_else(|e| e.into_inner());
                    guard = next;
                    if !guard.stop {
                        guard.flush_now();
                    }
                }
            })
            .ok();

        Self { pair, worker }
    }

    pub fn finish(mut self) {
        self.stop_and_flush();
    }

    fn stop_and_flush(&mut self) {
        let (lock, cv) = &*self.pair;
        {
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if guard.stop {
                return;
            }
            guard.stop = true;
            guard.flush_now();
        }
        cv.notify_all();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PlaytimeTracker {
    fn drop(&mut self) {
        self.stop_and_flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_json_round_trip() {
        let stats = PlayStats {
            total_playtime_secs: 3725,
            last_session_secs: 605,
            sessions: 4,
            last_played_unix: 1797950000,
        };
        assert_eq!(parse_json(&serialize_json(&stats)), stats);
    }
}
