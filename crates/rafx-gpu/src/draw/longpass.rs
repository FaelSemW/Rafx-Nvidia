// SPDX-License-Identifier: GPL-3.0-or-later
// Ported from sanzaru-js/Bedrock (`crates/larp-gpu/src/draw/longpass.rs`, GPL-3.0-or-later).

//! Records heap passes that took >= 5 ms so `dark` can report whether a black-screen
//! exit still hit a long pass.

use std::sync::{Mutex, PoisonError};
use std::time::Instant;

const LONG_US: u64 = 5_000;

pub(super) const FIRST: u32 = 1;
pub(super) const COPIES: u32 = 2;
pub(super) const RELEASES: u32 = 4;

#[derive(Clone, Copy)]
struct Pass {
    ended: Instant,
    us: u64,
    slots: usize,
    all: u32,
}

struct Last(Mutex<[Option<Pass>; 4]>);

static LAST: Last = Last(Mutex::new([None; 4]));

#[inline(never)]
pub(super) fn ended(us: u64, slots: usize, all: u32) {
    if us >= LONG_US {
        LAST.keep(Pass {
            ended: Instant::now(),
            us,
            slots,
            all,
        });
    }
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Fields {
    pub(crate) ms: Option<f64>,
    pub(crate) slots: Option<usize>,
    pub(crate) why: Option<&'static str>,
}

pub(crate) fn since(from: Instant) -> Fields {
    LAST.since(from)
}

impl Last {
    fn keep(&self, pass: Pass) {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.rotate_right(1);
        last[0] = Some(pass);
    }

    fn since(&self, from: Instant) -> Fields {
        let last = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match last
            .iter()
            .flatten()
            .filter(|p| p.ended > from)
            .max_by_key(|p| p.us)
        {
            Some(p) => Fields {
                ms: Some(p.us as f64 / 1e3),
                slots: Some(p.slots),
                why: Some(why(p.all)),
            },
            None => Fields::default(),
        }
    }
}

fn why(all: u32) -> &'static str {
    match all {
        0 => "named",
        COPIES => "all: list of changed copies incomplete",
        RELEASES => "all: list of released views incomplete",
        _ if all & FIRST == 0 => "all: both lists incomplete",
        _ => "all: first pass",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_longest_pass_of_the_frame_is_said_and_no_other_frames() {
        let last = Last(Mutex::new([None; 4]));
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let keep = |ms, us, slots, all| {
            last.keep(Pass {
                ended: at(ms),
                us,
                slots,
                all,
            })
        };
        assert_eq!(last.since(start), Fields::default());
        keep(10, 400_000, 1, FIRST);
        keep(110, 98_500, 83_112, RELEASES);
        keep(120, 6_000, 40, 0);
        let said = last.since(at(10));
        assert_eq!(said.ms, Some(98.5));
        assert_eq!(said.slots, Some(83_112));
        assert_eq!(said.why, Some("all: list of released views incomplete"));
        assert_eq!(last.since(at(110)).why, Some("named"));
        assert_eq!(last.since(at(120)), Fields::default());
        (0..4).for_each(|n| keep(200 + n, 5_000 + n, 2, COPIES));
        assert_eq!(last.since(start).ms, Some(5.003));
    }

    #[test]
    fn each_reason_has_its_words() {
        assert_eq!(why(FIRST | COPIES | RELEASES), "all: first pass");
        assert_eq!(why(COPIES), "all: list of changed copies incomplete");
        assert_eq!(why(COPIES | RELEASES), "all: both lists incomplete");
    }
}
