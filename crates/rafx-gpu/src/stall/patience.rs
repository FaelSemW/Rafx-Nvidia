//! Patience with a graphics card that is only overloaded.
//!
//! The title ends the run when 30 seconds pass without a frame. A card whose
//! memory is full can take longer than that for one submission, because the
//! system moves memory to the PC and back, and then goes on. So the title's
//! watchdog is fed (`crate::pipeline::make`, `feeder`) while no frame begins
//! and the card is what holds it: a thread waits for it, it has not finished
//! what it was sent, or a submission stands while its memory is full. Up to
//! [`MOST_S`] seconds without a frame, no longer.
//!
//! A title that stands for another reason ends after 30 seconds as before, and
//! a card that never goes on ends the run too. The wait for it does that, with
//! a line that names what was on the card (`crate::host::cardwait`): after 30
//! seconds in which the card finished nothing, or [`MOST_S`] where its memory
//! is full ([`memory_full`]). If nothing waits, the title's watchdog does it.
//!
//! Adapted from Bedrock (`crates/larp-gpu/src/stall/patience.rs`, GPL-3.0-or-later).

use std::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::thread::Thread;

use super::{Doing, SLOT, SLOTS, Slot, TAKEN, later, now_ms};

/// `RAFX_STALL_PATIENCE=0` (or `off`): the title ends the run after 30 seconds
/// without a frame, whatever the card does.
fn patience_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::enabled_by_default("RAFX_STALL_PATIENCE"))
}

/// How long the card must have held the frame to be what holds it.
const HELD_MS: u64 = 2_000;
/// How long no frame has begun when the feeding does. The watchdog needs 30
/// seconds, and a shorter stand has a line of its own.
const FEED_MS: u64 = 10_000;
/// The longest without a frame that is fed for, in seconds.
pub(crate) const MOST_S: u64 = 120;
/// How old an answer about the card's memory may be.
const FRESH_MS: u64 = 2_000;
/// How long the driver may take for that answer before it counts as stuck.
const STUCK_MS: u64 = 2_000;

/// The card's memory, as the driver last said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Memory {
    /// There is room, or nothing recent is known.
    #[default]
    Room,
    /// As much is in use as the target allows.
    Full,
    /// The driver does not answer.
    NoAnswer,
}

/// What may hold a late frame, at one look.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    /// The longest wait for the card that a thread of ours has noted.
    waited_ms: u64,
    /// The card has not finished all that it was sent.
    behind: bool,
    /// How long one submission has been prepared or waited for (0: none).
    submission_ms: u64,
    memory: Memory,
}

/// What holds the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// The card has been at work for so many milliseconds.
    Card(u64),
    /// A submission has stood for so long, with the card's memory full.
    Submission(u64),
}

/// What the log is told, with the milliseconds without a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Began(u64, Held, Memory),
    Over(u64),
    Ended(u64),
}

/// The frame under way, and the stand it is in, if any.
#[derive(Debug, Default)]
struct Stand {
    /// The frame that has not ended, and when it was first seen.
    frame: u64,
    since: u64,
    /// Since when each look has found the card behind.
    behind: Option<u64>,
    /// The card's memory was full, or the driver silent, at a look.
    full: bool,
    fed: bool,
    over: bool,
}

impl Stand {
    /// Whether the title's watchdog is fed now, and what there is to say.
    /// `look` is asked only when the frame is late.
    fn see(&mut self, now: u64, frame: u64, look: impl FnOnce() -> Seen) -> (bool, Option<Said>) {
        let ms = now.saturating_sub(self.since);
        if frame != self.frame {
            let said = self.fed.then_some(Said::Ended(ms));
            *self = Stand {
                frame,
                since: now,
                ..Stand::default()
            };
            return (false, said);
        }
        if ms < HELD_MS {
            return (false, None);
        }
        let seen = look();
        self.full |= seen.memory != Memory::Room;
        self.behind = seen.behind.then(|| self.behind.unwrap_or(now));
        if ms >= MOST_S * 1000 {
            let first = self.fed && !std::mem::replace(&mut self.over, true);
            return (false, first.then_some(Said::Over(ms)));
        }
        let behind_ms = self.behind.map_or(0, |since| now.saturating_sub(since));
        let card_ms = seen.waited_ms.max(behind_ms);
        let held = if card_ms >= HELD_MS {
            Held::Card(card_ms)
        } else if seen.memory != Memory::Room && seen.submission_ms >= HELD_MS {
            Held::Submission(seen.submission_ms)
        } else {
            return (false, None);
        };
        if ms < FEED_MS {
            return (false, None);
        }
        let first = !std::mem::replace(&mut self.fed, true);
        (true, first.then_some(Said::Began(ms, held, seen.memory)))
    }
}

/// The longest wait for the card noted in `slots`.
fn waited_ms(slots: &[Slot], now: u64) -> u64 {
    let waits = |s: &Slot| Doing::from(s.what.load(Relaxed)) == Doing::CardWait;
    let one = |s: &Slot| {
        let ms = waits(s).then(|| now.saturating_sub(s.since.load(Relaxed)));
        // (Noted anew in between: the time may be that of something else.)
        ms.filter(|_| waits(s))
    };
    slots.iter().filter_map(one).max().unwrap_or(0)
}

/// The driver's last answer about the card's memory. It is asked on a thread
/// of its own, as a driver that is stuck may never answer.
struct Answer {
    /// Since when the question under way has stood (0: there is none).
    asked: AtomicU64,
    /// When the last answer came (0: none yet), and what it was.
    came: AtomicU64,
    full: AtomicBool,
}

impl Answer {
    const fn none() -> Answer {
        Answer {
            asked: AtomicU64::new(0),
            came: AtomicU64::new(0),
            full: AtomicBool::new(false),
        }
    }

    fn ask(&self, clock: impl Fn() -> u64, full: impl FnOnce() -> Option<bool>) {
        self.asked.store(clock().max(1), Relaxed);
        self.full.store(full().unwrap_or(false), Relaxed);
        self.came.store(clock().max(1), Release);
        self.asked.store(0, Relaxed);
    }

    fn memory(&self, now: u64) -> Memory {
        let (asked, came) = (self.asked.load(Relaxed), self.came.load(Acquire));
        if asked != 0 && now.saturating_sub(asked) >= STUCK_MS {
            Memory::NoAnswer
        } else if came != 0 && now.saturating_sub(came) <= FRESH_MS && self.full.load(Relaxed) {
            Memory::Full
        } else {
            Memory::Room
        }
    }
}

static ANSWER: Answer = Answer::none();

/// The card's memory was full while the frame under way was late.
static FULL: AtomicBool = AtomicBool::new(false);

/// Whether a wait for the card is given [`MOST_S`] seconds: no frame begins,
/// and the card's memory was found full since the last one did.
pub(crate) fn memory_full() -> bool {
    FULL.load(Relaxed)
}

/// Kept by the thread that feeds the title's watchdog.
pub(crate) struct Patience {
    stand: Stand,
    /// The thread that asks the driver. It sleeps until a frame is late.
    asker: Option<Thread>,
}

impl Patience {
    pub(crate) fn new() -> Patience {
        super::start_writer();
        let asker = std::thread::Builder::new().name("rafx-card-ask".into()).spawn(|| {
            loop {
                std::thread::park();
                ANSWER.ask(now_ms, crate::cardmem::full_now);
            }
        });
        Patience {
            stand: Stand::default(),
            asker: asker.ok().map(|a| a.thread().clone()),
        }
    }

    /// Whether the title's watchdog is to be fed for the card's sake. While
    /// frames go on this only reads which one it is.
    pub(crate) fn look(&mut self) -> bool {
        if !patience_on() {
            FULL.store(false, Relaxed);
            return false;
        }
        let now = now_ms();
        let asker = &self.asker;
        let (feed, said) = self.stand.see(now, crate::frame::current(), || {
            if let Some(asker) = asker {
                asker.unpark();
            }
            let (phase, ms) = crate::host::submitting_phase();
            Seen {
                waited_ms: waited_ms(&SLOT[..(TAKEN.load(Relaxed) as usize).min(SLOTS)], now),
                behind: crate::host::card_behind(),
                submission_ms: if matches!(phase, 1 | 2) { ms } else { 0 },
                memory: ANSWER.memory(now),
            }
        });
        FULL.store(self.stand.full, Relaxed);
        if let Some(said) = said {
            later(move || tracing::warn!("{}", said.text()));
        }
        feed
    }
}

impl Said {
    fn text(self) -> String {
        match self {
            Said::Began(ms, held, memory) => {
                let held = match held {
                    Held::Card(ms) => format!("the graphics card has been at work for {ms} ms"),
                    Held::Submission(ms) => format!("a submission has stood for {ms} ms"),
                };
                let memory = match memory {
                    Memory::Room => "",
                    Memory::Full => " and the card's memory is full",
                    Memory::NoAnswer => " and the driver does not say how full the card's memory is",
                };
                format!(
                    "stall: no frame for {ms} ms, {held}{memory}: the title is kept from ending the run until \
                     {MOST_S} s have passed without a frame (RAFX_STALL_PATIENCE)"
                )
            }
            Said::Over(ms) => format!(
                "stall: no frame for {} s: the title is no longer kept from ending the run, which it does in about \
                 30 s unless a frame comes",
                ms / 1000
            ),
            Said::Ended(ms) => {
                format!("stall: frames go on after {ms} ms: the title was kept from ending the run meanwhile")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks(it: &mut Stand, from: u64, s: u64, seen: impl Fn(u64) -> Seen) -> (Vec<u64>, Vec<Said>) {
        let (mut fed, mut said) = (Vec::new(), Vec::new());
        for ms in (0..=s * 1000).step_by(500) {
            let (feed, words) = it.see(from + ms, it.frame, || seen(ms));
            fed.extend(feed.then_some(ms));
            said.extend(words);
        }
        (fed, said)
    }

    #[test]
    fn a_card_at_work_is_waited_for_from_10_to_120_seconds_and_no_longer() {
        let mut it = Stand::default();
        let waited = |ms: u64| Seen {
            waited_ms: ms,
            behind: true,
            ..Seen::default()
        };
        let (fed, said) = looks(&mut it, 0, 300, waited);
        assert_eq!((fed[0], fed[fed.len() - 1]), (10_000, 119_500));
        assert_eq!(fed.len(), 220, "at every look in between");
        assert_eq!(
            said,
            [
                Said::Began(10_000, Held::Card(10_000), Memory::Room),
                Said::Over(120_000)
            ]
        );
        // The next stand has all its time again.
        assert_eq!(
            it.see(301_000, 1, || panic!("asked")),
            (false, Some(Said::Ended(301_000)))
        );
        assert_eq!(looks(&mut it, 301_000, 20, waited).0[0], 10_000);
    }

    #[test]
    fn a_title_that_stands_for_another_reason_is_not_fed() {
        // A full memory alone is no reason: on a small card it often is.
        for memory in [Memory::Room, Memory::Full, Memory::NoAnswer] {
            let idle = Seen {
                memory,
                ..Seen::default()
            };
            assert_eq!(looks(&mut Stand::default(), 0, 60, |_| idle), (vec![], vec![]), "{memory:?}");
        }
        // Nor is a submission that stands with room on the card, or a card
        // that has something to do now and then.
        let stands = Seen {
            submission_ms: 60_000,
            ..Seen::default()
        };
        assert_eq!(looks(&mut Stand::default(), 0, 60, |_| stands), (vec![], vec![]));
        let at_times = |ms: u64| Seen {
            behind: ms % 1_500 != 0,
            waited_ms: ms % 1_500,
            ..Seen::default()
        };
        assert_eq!(looks(&mut Stand::default(), 0, 60, at_times), (vec![], vec![]));
    }

    #[test]
    fn a_card_that_goes_on_slowly_is_at_work_even_if_no_wait_is_long() {
        let behind = Seen {
            behind: true,
            ..Seen::default()
        };
        let (fed, _) = looks(&mut Stand::default(), 0, 30, |_| behind);
        assert_eq!((fed[0], fed.len()), (10_000, 41));
    }

    #[test]
    fn a_submission_that_stands_is_fed_for_only_with_a_full_card() {
        for memory in [Memory::Full, Memory::NoAnswer] {
            let seen = Seen {
                submission_ms: 11_000,
                memory,
                ..Seen::default()
            };
            let (fed, said) = looks(&mut Stand::default(), 0, 12, |_| seen);
            assert_eq!(fed.len(), 5);
            assert_eq!(said, [Said::Began(10_000, Held::Submission(11_000), memory)]);
        }
    }

    #[test]
    fn a_full_card_is_remembered_until_the_next_frame() {
        let mut it = Stand::default();
        let once = |ms: u64| if ms == 2_000 { Memory::Full } else { Memory::Room };
        looks(&mut it, 0, 3, |ms| Seen {
            memory: once(ms),
            ..Seen::default()
        });
        assert!(it.full);
        it.see(4_000, 1, || panic!("asked"));
        assert!(!it.full);
    }

    #[test]
    fn a_frame_in_time_asks_nothing_and_says_nothing() {
        let mut it = Stand::default();
        for frame in 1..100 {
            for ms in [0, 1_500] {
                assert_eq!(it.see(frame * 1_900 + ms, frame, || panic!("asked")), (false, None));
            }
        }
    }

    #[test]
    fn only_waits_for_the_card_count_and_the_longest_of_them() {
        let slots = [const { Slot::free() }; 3];
        let note = |i: usize, what: Doing, since: u64| {
            slots[i].what.store(what as u32, Relaxed);
            slots[i].since.store(since, Relaxed);
        };
        note(0, Doing::GuardsLock, 1_000);
        note(1, Doing::Idle, 0);
        assert_eq!(waited_ms(&slots, 10_000), 0);
        note(1, Doing::CardWait, 7_000);
        note(2, Doing::CardWait, 4_000);
        assert_eq!(waited_ms(&slots, 10_000), 6_000);
    }

    #[test]
    fn an_old_answer_about_the_memory_says_nothing_and_a_missing_one_does() {
        let answer = Answer::none();
        assert_eq!(answer.memory(60_000), Memory::Room);
        answer.ask(|| 10_000, || Some(true));
        assert_eq!(answer.memory(12_000), Memory::Full);
        assert_eq!(answer.memory(12_001), Memory::Room);
        for room in [Some(false), None] {
            answer.ask(|| 13_000, || room);
            assert_eq!(answer.memory(13_000), Memory::Room);
        }
        let slow = || {
            assert_eq!(answer.memory(21_999), Memory::Room);
            assert_eq!(answer.memory(22_000), Memory::NoAnswer);
            Some(true)
        };
        answer.ask(|| 20_000, slow);
        assert_eq!(answer.memory(22_000), Memory::Full);
    }

    #[test]
    fn the_log_says_what_holds_the_frame_and_until_when() {
        let text = Said::Began(10_250, Held::Card(9_800), Memory::Full).text();
        assert_eq!(
            text,
            "stall: no frame for 10250 ms, the graphics card has been at work for 9800 ms and the card's memory is \
             full: the title is kept from ending the run until 120 s have passed without a frame (RAFX_STALL_PATIENCE)"
        );
        assert!(Said::Over(120_400).text().starts_with("stall: no frame for 120 s: the title is no longer kept"));
    }
}
