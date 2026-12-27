//! Keyboard, gamepad, key-repeat, and live key-rebind handling for F10.

use super::*;
use crate::modules::gameinput::mnk;
use crate::settings::state;

fn is_alt(vk: u8) -> bool {
    matches!(vk, 0x12 | 0xA4 | 0xA5)
}

impl Rebind {
    pub(super) fn next_key(&mut self, raw_vks: &[u8]) -> Option<u8> {
        self.ignored.retain(|key| raw_vks.contains(key));
        if raw_vks.contains(&0x0D) && raw_vks.iter().copied().any(is_alt) {
            self.pending_alt = None;
            for &vk in raw_vks {
                if (vk == 0x0D || is_alt(vk)) && !self.ignored.contains(&vk) {
                    self.ignored.push(vk);
                }
            }
        }
        let mut fresh = raw_vks
            .iter()
            .copied()
            .filter(|vk| *vk != 0 && !self.ignored.contains(vk));
        let key = fresh
            .clone()
            .find(|&vk| !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5))
            .or_else(|| fresh.next());
        if key.is_some_and(is_alt) {
            self.pending_alt = key;
            return None;
        }
        key.or_else(|| self.pending_alt.take())
    }
}

pub fn input(held: u32, anything: bool) -> bool {
    input_with_keys(held, anything, &[])
}

pub fn input_with_keys(held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };
    poll_at(s, held, anything, raw_vks, Instant::now())
}

pub(super) fn poll_at(s: &mut State, held: u32, anything: bool, raw_vks: &[u8], now: Instant) -> bool {
    let mut dirty = false;

    if held & FIRST_PERSON != 0 && s.menu.held & FIRST_PERSON == 0 {
        if let Some(o_idx) = option_idx(s, "first_person") {
            let next = match s.opts[o_idx].wanted {
                Some(super::super::PickValue::Choice(i)) => Some(1 - i.min(1)),
                _ => Some(1),
            };
            change::write_option(s, o_idx, next);
            dirty = true;
        }
    }

    if let Some(hold) = &s.menu.swallow {
        if (!anything && held == 0) || now >= hold.deadline {
            s.menu.swallow = None;
        } else {
            s.menu.held = held;
            return true;
        }
    }

    if held & TOGGLE != 0 && s.menu.held & TOGGLE == 0 {
        if s.menu.open {
            change::flush(s);
            close(s, now);
        } else {
            open(s);
            dirty = true;
        }
        s.menu.held = held;
        view::refresh(s, now, dirty);
        return s.menu.open || s.menu.swallow.is_some();
    }

    if !s.menu.open {
        s.menu.held = held;
        return false;
    }

    // Active key rebind capture
    if let Some(mut rb) = s.menu.rebind.take() {
        let mouse_vk = mnk::take_rebind_mouse_vk();
        if rb.wait_release {
            if raw_vks.is_empty() && held == 0 && mouse_vk.is_none() {
                rb.wait_release = false;
            }
            s.menu.rebind = Some(rb);
            s.menu.held = held;
            return true;
        }
        if let Some(mvk) = mouse_vk {
            mnk::set_capturing_rebind(false);
            let res = controls::bind(rb.control_idx, Some(mvk));
            s.menu.report(res, "Updated binding.");
            dirty = true;
        } else if let Some(vk) = rb.next_key(raw_vks) {
            mnk::set_capturing_rebind(false);
            match vk {
                0x1B /* Esc */ => {
                    s.menu.report(Ok(()), "Rebind cancelled.");
                }
                0x2E /* Delete */ => {
                    let res = controls::bind(rb.control_idx, None);
                    s.menu.report(res, "Binding cleared.");
                }
                other => {
                    let res = controls::bind(rb.control_idx, Some(other));
                    s.menu.report(res, "Updated binding.");
                }
            }
            dirty = true;
        } else {
            s.menu.rebind = Some(rb);
            s.menu.held = held;
            return true;
        }
        view::refresh(s, now, dirty);
        s.menu.held = held;
        return true;
    }

    if held & BACK != 0 && s.menu.held & BACK == 0 {
        change::flush(s);
        close(s, now);
        s.menu.held = held;
        return true;
    }

    let fresh = held & !s.menu.held;
    if fresh & PREV_PAGE != 0 {
        let prev = (s.menu.page + Tab::ALL.len() - 1) % Tab::ALL.len();
        dirty |= act(s, Action::Tab(prev), now);
    } else if fresh & NEXT_PAGE != 0 {
        let next = (s.menu.page + 1) % Tab::ALL.len();
        dirty |= act(s, Action::Tab(next), now);
    } else if fresh & CONFIRM != 0 {
        dirty |= act(s, Action::Press, now);
    }

    let dir_held = held & DIRECTIONS;
    let dir_step = if fresh & DIRECTIONS != 0 {
        s.menu.repeat = Some((fresh & DIRECTIONS, now + REPEAT_AFTER));
        Some(fresh & DIRECTIONS)
    } else if dir_held != 0 {
        if let Some((prev_dir, due)) = s.menu.repeat
            && (dir_held & prev_dir) != 0
            && now >= due
        {
            s.menu.repeat = Some((prev_dir, now + REPEAT_EVERY));
            Some(prev_dir)
        } else {
            None
        }
    } else {
        s.menu.repeat = None;
        None
    };

    if let Some(d) = dir_step {
        if d & UP != 0 {
            move_selection(s, -1, now, &mut dirty);
        } else if d & DOWN != 0 {
            move_selection(s, 1, now, &mut dirty);
        } else if d & LEFT != 0 {
            dirty |= act(s, Action::Step(-1), now);
        } else if d & RIGHT != 0 {
            dirty |= act(s, Action::Step(1), now);
        }
    }

    dirty |= change::poll_pending(s, now);
    let ptr = pointer::take();
    dirty |= mouse::poll(s, ptr, now);

    view::refresh(s, now, dirty);
    s.menu.held = held;
    s.menu.open
}

fn move_selection(s: &mut State, delta: isize, now: Instant, dirty: &mut bool) {
    let selectable: Vec<Item> = s.menu.items.iter().filter_map(|&x| x).collect();
    if selectable.is_empty() {
        return;
    }
    let cur = s
        .menu
        .selected()
        .and_then(|sel| selectable.iter().position(|&x| x == sel))
        .unwrap_or(0);
    let len = selectable.len() as isize;
    let next = ((cur as isize + delta).rem_euclid(len)) as usize;
    if act(s, Action::Select(selectable[next]), now) {
        s.menu.reveal = true;
        *dirty = true;
    }
}

pub(super) fn open(s: &mut State) {
    s.menu.open = true;
    s.menu.reveal = true;
    s.menu.leave();
    s.menu.repeat = None;
    pointer::set_open(true);
    s.menu.items = view::selectable_items(s);
    if s.menu.selected().is_none_or(|sel| !s.menu.items.contains(&Some(sel))) {
        s.menu.positions[s.menu.page].item = s.menu.items.iter().flatten().copied().next();
    }
    mnk::set_menu_open(true);
}

pub(super) fn close(s: &mut State, now: Instant) {
    s.menu.open = false;
    s.menu.rebind = None;
    mnk::set_capturing_rebind(false);
    pointer::set_open(false);
    s.menu.shown = None;
    s.menu.hover = None;
    s.menu.drag = None;
    s.menu.swallow = Some(CloseHold {
        deadline: now + SWALLOW_MAX,
    });
    mnk::set_menu_open(false);
    rafx_gpu::overlay::hide();
}
