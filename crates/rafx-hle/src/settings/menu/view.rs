//! Builds [`SettingsView`] from current `State` and keeps selected rows scrolled into view.

use rafx_game::settings::When;
use rafx_gpu::overlay;
use rafx_gpu::overlay::ui::{Control, Entry, Inspector, KeyHint, SettingsView};

use super::*;
use crate::modules::gameinput::{self, LastInput, mnk};

const STATS_INTERVAL: Duration = Duration::from_millis(500);

pub(super) fn selectable_items(s: &State) -> Vec<Option<Item>> {
    let tab = Tab::ALL[s.menu.page];
    let mut items = Vec::new();
    for g in catalog::groups(tab) {
        let mut group_items = Vec::new();
        for &item in g.items {
            if is_visible(s, item) {
                group_items.push(item);
            }
        }
        if !group_items.is_empty() || g.major {
            items.push(None); // Heading
            for item in group_items {
                items.push(Some(item));
            }
        }
    }
    items
}

fn is_visible(s: &State, item: Item) -> bool {
    match item {
        Item::Option(key) => option(s, key).is_some() && relevant_for_state(s, key),
        Item::Control(_) => true,
    }
}

pub(super) fn refresh(s: &mut State, now: Instant, force: bool) {
    if !s.menu.open {
        return;
    }
    let sample_due = s
        .menu
        .sampled
        .is_none_or(|t| now.duration_since(t) >= STATS_INTERVAL);
    if !force && !sample_due && s.menu.shown.is_some() {
        return;
    }
    if sample_due || s.menu.shown.is_none() {
        s.menu.sampled = Some(now);
        s.menu.vram_cache = overlay::vram_snapshot();
        s.menu.frame_gen = framegen::note("frame_generation").unwrap_or_default();
    }

    s.menu.items = selectable_items(s);
    if s.menu.selected().is_none_or(|sel| !s.menu.items.contains(&Some(sel))) {
        s.menu.positions[s.menu.page].item = s.menu.items.iter().flatten().copied().next();
    }

    let tab = Tab::ALL[s.menu.page];
    let mut entries = Vec::with_capacity(s.menu.items.len());
    let mut inspector = None;
    let mut selected_row = None;

    for g in catalog::groups(tab) {
        let visible_items: Vec<Item> = g.items.iter().copied().filter(|&i| is_visible(s, i)).collect();
        if visible_items.is_empty() && !g.major {
            continue;
        }
        entries.push(Entry::Heading {
            title: g.title.to_owned(),
            note: g.note.map(str::to_owned),
            major: g.major,
        });
        for item in visible_items {
            let row_idx = entries.len();
            let is_selected = s.menu.selected() == Some(item);
            if is_selected {
                selected_row = Some(row_idx);
            }
            entries.push(build_entry(s, item));
            if is_selected {
                inspector = Some(build_inspector(s, item));
            }
        }
    }

    let active_drag = match s.menu.drag {
        Some(mouse::Drag::Slider(..)) => selected_row,
        _ => None,
    };
    let tabs: Vec<String> = Tab::ALL.iter().map(|t| t.name().to_owned()).collect();
    let hints = build_hints();

    let mut view = SettingsView {
        tabs,
        active_tab: s.menu.page,
        entries,
        selected: selected_row,
        hovered: s.menu.hover,
        active_drag,
        scroll: s.menu.positions[s.menu.page].scroll,
        vram: s.menu.vram_cache.clone(),
        inspector,
        status: s.menu.status.clone(),
        hints,
        version_label: "RAFX 1.2.4".to_owned(),
        opacity_percent: overlay::opacity(),
    };

    if std::mem::take(&mut s.menu.reveal)
        && let Some(sel) = selected_row
        && let Some((row_top, row_h, list_h)) = view.entry_bounds(sel)
    {
        let mut sc = view.scroll.clamp(0.0, view.scroll_most());
        if row_top < sc + 4.0 {
            sc = (row_top - 4.0).max(0.0);
        } else if row_top + row_h > sc + list_h - 4.0 {
            sc = (row_top + row_h - list_h + 4.0).clamp(0.0, view.scroll_most());
        }
        view.scroll = sc;
        s.menu.positions[s.menu.page].scroll = sc;
    } else {
        let clamped = view.scroll.clamp(0.0, view.scroll_most());
        view.scroll = clamped;
        s.menu.positions[s.menu.page].scroll = clamped;
    }

    s.menu.shown = Some(view.clone());
    overlay::show_settings(view);
}

fn build_entry(s: &State, item: Item) -> Entry {
    match item {
        Item::Option(key) => {
            let o = option(s, key).expect("option visible");
            let w = catalog::words(key);
            let ordered = catalog::order(o.def);
            let pending_idx = s.menu.shown_index(item);
            let raw_idx = pending_idx.unwrap_or_else(|| change::current_choice_idx(o));
            let disabled = o.env.is_some() || catalog::kind(o.def) == catalog::Kind::Fixed;
            let text_val = o
                .env
                .as_ref()
                .map(|(t, _)| catalog::choice(key, Box::leak(t.clone().into_boxed_str())).into_owned())
                .unwrap_or_else(|| match (pending_idx, o.wanted) {
                    (None, Some(super::super::PickValue::Custom(v))) => o.number(v),
                    _ => catalog::choice(key, o.def.choices[raw_idx].text).into_owned(),
                });

            let control = if disabled {
                Control::Fixed(text_val)
            } else {
                match catalog::kind(o.def) {
                    catalog::Kind::Switch => {
                        let on = o.def.choices.get(raw_idx).is_some_and(|c| c.value != 0.0);
                        Control::Switch(on)
                    }
                    catalog::Kind::Slider => {
                        let pos = ordered.iter().position(|&i| i == raw_idx).unwrap_or(0);
                        let frac = if ordered.len() > 1 {
                            pos as f32 / (ordered.len() - 1) as f32
                        } else {
                            0.0
                        };
                        Control::Slider {
                            value: text_val,
                            fraction: frac,
                        }
                    }
                    catalog::Kind::Stepper => {
                        let pos = ordered.iter().position(|&i| i == raw_idx).unwrap_or(0);
                        Control::Stepper {
                            value: text_val,
                            index: pos,
                            count: ordered.len(),
                        }
                    }
                    catalog::Kind::Fixed => Control::Fixed(text_val),
                }
            };

            Entry::Option {
                label: w.label.to_owned(),
                control,
                changed: !change::is_option_default(o),
                disabled,
            }
        }
        Item::Control(id) => {
            let (label, _) = controls::words(id);
            let listening = controls::is_bind(id).is_some_and(|bi| {
                s.menu.rebind.as_ref().is_some_and(|rb| rb.control_idx == bi)
            });
            let shown = s.menu.shown_index(item);
            let disabled = controls::fixed(id).is_some()
                || (!controls::is_overlay_pref(id) && controls::active().is_err());
            Entry::Option {
                label: label.to_owned(),
                control: controls::control(id, shown, listening),
                changed: !controls::is_default(id),
                disabled,
            }
        }
    }
}

fn build_inspector(s: &State, item: Item) -> Inspector {
    match item {
        Item::Option(key) => {
            let o = option(s, key).expect("option visible");
            let w = catalog::words(key);
            let current = match (&o.env, o.wanted) {
                (Some((t, _)), _) => t.clone(),
                (None, Some(super::super::PickValue::Custom(v))) => o.number(v),
                _ => catalog::choice(key, o.def.choices[change::current_choice_idx(o)].text).into_owned(),
            };
            let default_value = match o.def.target.layer_default() {
                Some(d) => d.to_owned(),
                None => match o.title {
                    Some(v) => format!("Title ({})", o.number(v)),
                    None => "Title default".to_owned(),
                },
            };
            let st = super::super::ours_status(o.def.target);
            let note = if let Some(var) = o.def.env.filter(|_| o.env.is_some()) {
                Some(format!("Fixed by launcher/environment ({var})."))
            } else if matches!(key, "frame_generation" | "frame_generator") && !s.menu.frame_gen.is_empty() {
                Some(s.menu.frame_gen.clone())
            } else if !st.is_empty() {
                Some(st)
            } else {
                match o.when(s.live) {
                    When::Start(why) => Some(format!("Applies on next game launch ({why}).")),
                    When::Reset => Some("Rebuilds renderer targets cleanly when changed.".to_owned()),
                    When::Now => None,
                }
            };
            let can_reset = o.env.is_none() && !change::is_option_default(o);
            Inspector {
                title: w.label.to_owned(),
                about: w.about.to_owned(),
                current,
                default_value,
                can_reset,
                note,
            }
        }
        Item::Control(id) => {
            let (label, about) = controls::words(id);
            let listening = controls::is_bind(id).is_some_and(|bi| {
                s.menu.rebind.as_ref().is_some_and(|rb| rb.control_idx == bi)
            });
            let current = match controls::control(id, s.menu.shown_index(item), listening) {
                Control::Switch(on) => if on { "On" } else { "Off" }.to_owned(),
                Control::Slider { value, .. } | Control::Stepper { value, .. } | Control::Key { text: value, .. } | Control::Fixed(value) => value,
                Control::Button(_) => String::new(),
            };
            let note = if let Some((var, _)) = controls::fixed(id) {
                Some(format!("Fixed by environment ({var})."))
            } else if listening {
                Some("Press any key or mouse button. Esc cancels, Delete clears.".to_owned())
            } else if !controls::is_overlay_pref(id) && let Err(why) = controls::active() {
                Some(why.to_owned())
            } else {
                None
            };
            let can_reset = controls::fixed(id).is_none()
                && !controls::is_reset_all(id)
                && !controls::is_default(id)
                && (controls::is_overlay_pref(id) || controls::active().is_ok());
            Inspector {
                title: label.to_owned(),
                about: about.to_owned(),
                current,
                default_value: controls::default_text(id),
                can_reset,
                note,
            }
        }
    }
}

fn build_hints() -> Vec<KeyHint> {
    let prompt = match mnk::prompt_mode() {
        mnk::PromptMode::Auto => gameinput::last_input(),
        mnk::PromptMode::Keys => Some(LastInput::KeyboardMouse),
        mnk::PromptMode::Xbox => Some(LastInput::Pad),
        mnk::PromptMode::PlayStation => Some(LastInput::PlayStationPad),
    };
    match prompt {
        Some(LastInput::Pad) => vec![
            KeyHint { keys: vec!["D-Pad".into()], label: "Move".into() },
            KeyHint { keys: vec!["LB".into(), "RB".into()], label: "Tabs".into() },
            KeyHint { keys: vec!["A".into()], label: "Change".into() },
            KeyHint { keys: vec!["B".into()], label: "Close".into() },
        ],
        Some(LastInput::PlayStationPad) => vec![
            KeyHint { keys: vec!["D-Pad".into()], label: "Move".into() },
            KeyHint { keys: vec!["L1".into(), "R1".into()], label: "Tabs".into() },
            KeyHint { keys: vec!["Cross".into()], label: "Change".into() },
            KeyHint { keys: vec!["Circle".into()], label: "Close".into() },
        ],
        _ => vec![
            KeyHint { keys: vec!["Up/Dn".into()], label: "Select".into() },
            KeyHint { keys: vec!["Tab/Click".into()], label: "Switch tab".into() },
            KeyHint { keys: vec!["Enter".into()], label: "Change".into() },
            KeyHint { keys: vec!["Esc".into()], label: "Close".into() },
        ],
    }
}
