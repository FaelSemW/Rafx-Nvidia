//! Live option edits, slider debouncing, persistence to `settings.ini`, and defaults reset.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use rafx_game::settings::When;

use super::*;
use crate::modules::gameinput::mnk;

const SLIDER_DEBOUNCE: Duration = Duration::from_millis(160);

pub(super) fn flush(s: &mut State) -> bool {
    let Some(pending) = s.menu.pending.take() else {
        return true;
    };
    commit_item(s, pending.item, pending.index)
}

pub(super) fn poll_pending(s: &mut State, now: Instant) -> bool {
    let Some(pending) = &s.menu.pending else {
        return false;
    };
    if now < pending.due {
        return false;
    }
    let pending = s.menu.pending.take().unwrap();
    commit_item(s, pending.item, pending.index);
    true
}

pub(super) fn edit(s: &mut State, item: Item, action: Action, now: Instant) -> bool {
    match action {
        Action::Reset => {
            s.menu.pending = None;
            return reset_item(s, item);
        }
        Action::Press => {
            if let Item::Control(id) = item {
                if let Some(ctrl_idx) = controls::is_bind(id) {
                    if let Err(reason) = controls::active() {
                        s.menu.report(Err(reason.to_owned()), "");
                        return true;
                    }
                    let ignored: Vec<u8> = Vec::new();
                    mnk::set_capturing_rebind(true);
                    s.menu.rebind = Some(Rebind {
                        control_idx: ctrl_idx,
                        wait_release: true,
                        ignored,
                        pending_alt: None,
                    });
                    s.menu.status = None;
                    return true;
                }
                if controls::is_reset_all(id) {
                    if !s.menu.armed {
                        s.menu.armed = true;
                        s.menu.report(
                            Ok(()),
                            "Click Reset again or press Enter to confirm restoring all default key bindings.",
                        );
                        return true;
                    }
                    s.menu.armed = false;
                    let res = controls::reset(id);
                    s.menu.report(res, "All controls restored to default.");
                    return true;
                }
            }
            // Treat Press on Switch/Stepper/Fixed as toggling Switch or cycling forward.
            if let Item::Option(key) = item
                && let Some(o_idx) = option_idx(s, key)
                && catalog::kind(s.opts[o_idx].def) == catalog::Kind::Switch
            {
                let cur = s.menu.shown_index(item).unwrap_or_else(|| current_choice_idx(&s.opts[o_idx]));
                let next = 1 - cur.min(1);
                if s.opts[o_idx].env.is_some() {
                    let var = s.opts[o_idx].def.env.unwrap_or("ENV");
                    s.menu.report(Err(format!("Locked by {var} environment variable.")), "");
                    return true;
                }
                s.menu.pending = None;
                commit_item(s, item, next);
                return true;
            }
            return step_or_toggle(s, item, 1, false, now);
        }
        Action::Step(delta) => return step_or_toggle(s, item, delta, false, now),
        Action::Fraction(frac) => return set_fraction(s, item, frac, now),
        _ => return false,
    }
}

fn step_or_toggle(s: &mut State, item: Item, delta: i32, _commit_now: bool, now: Instant) -> bool {
    match item {
        Item::Option(key) => {
            let Some(o_idx) = option_idx(s, key) else {
                return false;
            };
            let o = &s.opts[o_idx];
            if let Some(var) = o.def.env.filter(|_| o.env.is_some()) {
                s.menu.report(Err(format!("Locked by {var} environment variable.")), "");
                return true;
            }
            if catalog::kind(o.def) == catalog::Kind::Fixed {
                s.menu.report(Err("Set in the launcher before starting the game.".to_owned()), "");
                return true;
            }
            let ordered = catalog::order(o.def);
            if ordered.is_empty() {
                return false;
            }
            let current_raw = s.menu.shown_index(item).unwrap_or_else(|| current_choice_idx(o));
            let pos = ordered.iter().position(|&i| i == current_raw).unwrap_or(0);
            let next_pos = (pos as isize + delta as isize).clamp(0, ordered.len() as isize - 1) as usize;
            let to_idx = ordered[next_pos];
            if catalog::kind(o.def) == catalog::Kind::Slider && s.menu.drag.is_some() {
                s.menu.pending = Some(Pending {
                    item,
                    index: to_idx,
                    due: now + SLIDER_DEBOUNCE,
                });
                true
            } else {
                s.menu.pending = None;
                commit_item(s, item, to_idx);
                true
            }
        }
        Item::Control(id) => {
            if let Some((var, _)) = controls::fixed(id) {
                s.menu.report(Err(format!("Locked by {var} environment variable.")), "");
                return true;
            }
            let cnt = controls::count(id);
            if cnt == 0 {
                return false;
            }
            let cur = s.menu.shown_index(item).unwrap_or_else(|| controls::index(id));
            let next = if cnt == 2 {
                1 - cur
            } else {
                (cur as isize + delta as isize).clamp(0, cnt as isize - 1) as usize
            };
            s.menu.pending = None;
            let res = controls::apply(id, next);
            if res.is_err() {
                s.menu.report(res, "");
            } else {
                s.menu.status = None;
            }
            true
        }
    }
}

fn set_fraction(s: &mut State, item: Item, frac: f32, now: Instant) -> bool {
    let f = frac.clamp(0.0, 1.0);
    match item {
        Item::Option(key) => {
            let Some(o_idx) = option_idx(s, key) else {
                return false;
            };
            let o = &s.opts[o_idx];
            if let Some(var) = o.def.env.filter(|_| o.env.is_some()) {
                s.menu.report(Err(format!("Locked by {var} environment variable.")), "");
                return true;
            }
            let ordered = catalog::order(o.def);
            if ordered.is_empty() {
                return false;
            }
            let pos = (f * (ordered.len() - 1) as f32).round() as usize;
            let to_idx = ordered[pos.min(ordered.len() - 1)];
            if s.menu.drag.is_some() {
                s.menu.pending = Some(Pending {
                    item,
                    index: to_idx,
                    due: now + SLIDER_DEBOUNCE,
                });
            } else {
                s.menu.pending = None;
                commit_item(s, item, to_idx);
            }
            true
        }
        Item::Control(id) => {
            if let Some((var, _)) = controls::fixed(id) {
                s.menu.report(Err(format!("Locked by {var} environment variable.")), "");
                return true;
            }
            let cnt = controls::count(id);
            if cnt < 2 {
                return false;
            }
            let idx = (f * (cnt - 1) as f32).round() as usize;
            if controls::is_overlay_pref(id) {
                let _ = controls::apply(id, idx.min(cnt - 1));
                s.menu.pending = None;
            } else if s.menu.drag.is_some() {
                s.menu.pending = Some(Pending {
                    item,
                    index: idx.min(cnt - 1),
                    due: now + SLIDER_DEBOUNCE,
                });
            } else {
                s.menu.pending = None;
                let res = controls::apply(id, idx.min(cnt - 1));
                if res.is_err() {
                    s.menu.report(res, "");
                }
            }
            true
        }
    }
}

fn reset_item(s: &mut State, item: Item) -> bool {
    match item {
        Item::Option(key) => {
            let Some(o_idx) = option_idx(s, key) else {
                return false;
            };
            if let Some(var) = s.opts[o_idx].def.env.filter(|_| s.opts[o_idx].env.is_some()) {
                s.menu.report(Err(format!("Locked by {var} environment variable.")), "");
                return true;
            }
            write_option(s, o_idx, None);
            s.menu.status = None;
            true
        }
        Item::Control(id) => {
            let res = controls::reset(id);
            let msg = if controls::is_overlay_pref(id) {
                "Restored overlay default."
            } else {
                "Restored default control."
            };
            s.menu.report(res, msg);
            true
        }
    }
}

fn commit_item(s: &mut State, item: Item, index: usize) -> bool {
    match item {
        Item::Option(key) => {
            let Some(o_idx) = option_idx(s, key) else {
                return false;
            };
            if s.opts[o_idx].env.is_some() {
                return false;
            }
            write_option(s, o_idx, Some(index));
            true
        }
        Item::Control(id) => {
            let res = controls::apply(id, index);
            if let Err(err) = res {
                s.menu.report(Err(err), "");
                return false;
            }
            true
        }
    }
}

pub(super) fn write_option(s: &mut State, o: usize, to: Option<usize>) {
    let pick = to.map(super::super::PickValue::Choice);
    let opt = &mut s.opts[o];
    if opt.wanted == pick {
        return;
    }
    let def = opt.def;
    opt.wanted = pick;
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    if let Err(e) = super::super::save(&s.path, &s.file.text()) {
        s.menu.report(Err(format!("Could not save settings.ini: {e}")), "");
        return;
    }

    let opt = &mut s.opts[o];
    match opt.when(s.live) {
        When::Now | When::Reset if !def.target.in_block() => {
            opt.running = pick;
            super::super::ours(def.target, to.map(|i| def.choices[i].value));
        }
        When::Now | When::Reset => {
            opt.queued = Some(pick);
            super::super::QUEUED.store(true, Ordering::Release);
        }
        When::Start(why) => {
            s.menu.report(Ok(()), &format!("Saved for next launch ({why})."));
        }
    }
}

pub(super) fn current_choice_idx(o: &Opt) -> usize {
    if let Some(super::super::PickValue::Choice(i)) = o.wanted {
        return i;
    }
    if let Some(v) = o.wanted_value().or(o.title)
        && let Some((i, _)) = o
            .def
            .choices
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.value - v).abs().total_cmp(&(b.value - v).abs()))
    {
        return i;
    }
    if let Some(def_name) = o.def.target.layer_default()
        && let Some(i) = o
            .def
            .choices
            .iter()
            .position(|c| def_name.to_ascii_lowercase().starts_with(c.text))
    {
        return i;
    }
    0
}

pub(super) fn is_option_default(o: &Opt) -> bool {
    o.wanted.is_none()
}
