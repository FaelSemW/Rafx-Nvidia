//! F10 interactive overlay menu (`rafx_gpu::overlay`): keyboard, controller,
//! and Win32 pointer all operate on the same selected catalog item.

mod catalog;
mod change;
mod controls;
mod framegen;
mod input;
mod mouse;
pub(crate) mod pointer;
mod view;

#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use rafx_gpu::overlay::ui::{SettingsView, Status, Target, Vram};

use super::{Opt, State};
use catalog::{Item, Tab};
pub use input::{input, input_with_keys};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// F7 switches the `first_person` option even when the menu is closed.
pub const FIRST_PERSON: u32 = 0x200;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
const SWALLOW_MAX: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
struct Rebind {
    control_idx: usize,
    wait_release: bool,
    ignored: Vec<u8>,
    pending_alt: Option<u8>,
}

struct CloseHold {
    deadline: Instant,
}

#[derive(Clone, Copy, Default)]
struct Position {
    item: Option<Item>,
    scroll: f32,
}

struct Pending {
    item: Item,
    index: usize,
    due: Instant,
}

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    positions: [Position; Tab::ALL.len()],
    pending: Option<Pending>,
    rebind: Option<Rebind>,
    armed: bool,
    held: u32,
    repeat: Option<(u32, Instant)>,
    swallow: Option<CloseHold>,
    status: Option<Status>,
    hover: Option<Target>,
    drag: Option<mouse::Drag>,
    items: Vec<Option<Item>>,
    shown: Option<SettingsView>,
    reveal: bool,
    sampled: Option<Instant>,
    vram_cache: Option<Vram>,
    frame_gen: String,
}

impl Menu {
    fn selected(&self) -> Option<Item> {
        self.positions[self.page].item
    }

    fn shown_index(&self, item: Item) -> Option<usize> {
        self.pending
            .as_ref()
            .filter(|p| p.item == item)
            .map(|p| p.index)
    }

    fn report(&mut self, result: Result<(), String>, success: &str) {
        self.status = Some(match result {
            Ok(()) => Status {
                text: success.into(),
                problem: false,
            },
            Err(text) => Status { text, problem: true },
        });
    }

    fn leave(&mut self) {
        self.status = None;
        self.armed = false;
        self.drag = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Select(Item),
    Tab(usize),
    Step(i32),
    Press,
    Fraction(f32),
    Reset,
    Scroll(f32),
    Release,
    Close,
}

fn act(s: &mut State, action: Action, now: Instant) -> bool {
    match action {
        Action::Close => {
            change::flush(s);
            input::close(s, now);
        }
        Action::Tab(page) => {
            if s.menu.page == page || page >= Tab::ALL.len() {
                return false;
            }
            s.menu.leave();
            if !change::flush(s) {
                return true;
            }
            s.menu.page = page;
            s.menu.hover = None;
        }
        Action::Select(item) => {
            if s.menu.selected() == Some(item) {
                return false;
            }
            s.menu.leave();
            if !change::flush(s) {
                return true;
            }
            s.menu.positions[s.menu.page].item = Some(item);
        }
        Action::Scroll(to) => {
            let Some(view) = &s.menu.shown else {
                return false;
            };
            let scroll = to.clamp(0.0, view.scroll_most());
            if (scroll - view.scroll).abs() < 0.05 {
                return false;
            }
            s.menu.positions[s.menu.page].scroll = scroll;
            s.menu.hover = None;
        }
        Action::Release => {
            s.menu.drag = None;
            let waiting = s.menu.pending.is_some();
            change::flush(s);
            return waiting;
        }
        _ => {
            let Some(item) = s.menu.selected() else {
                return false;
            };
            return change::edit(s, item, action, now);
        }
    }
    true
}

fn option_idx(s: &State, key: &str) -> Option<usize> {
    s.opts.iter().position(|o| o.def.key == key)
}

fn option<'a>(s: &'a State, key: &str) -> Option<&'a Opt> {
    s.opts.iter().find(|o| o.def.key == key)
}

pub(super) fn relevant_for_state(s: &State, key: &str) -> bool {
    catalog::relevant(key, &|dep| {
        let idx = option_idx(s, dep);
        let opt = idx.map(|i| &s.opts[i]);
        let item = Item::Option(opt.map_or("", |o| o.def.key));
        if let Some(pending_idx) = s.menu.shown_index(item)
            && let Some(o) = opt
            && pending_idx < o.def.choices.len()
        {
            return o.def.choices[pending_idx].value;
        }
        opt.and_then(|o| o.env.as_ref().map(|e| e.1).or_else(|| o.wanted.map(|i| o.def.choices[i].value)))
            .or_else(|| opt.and_then(|o| o.title))
            .unwrap_or(0.0)
    })
}
