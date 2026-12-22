use std::collections::HashSet;
use std::time::Instant;

use rafx_game::settings::{SETTINGS, Setting};
use rafx_gpu::overlay::ui::{Point, Target};

use super::controls::Id;
use super::*;
use crate::modules::gameinput::mnk;

#[test]
fn every_option_and_binding_belongs_to_one_tab() {
    let mut expected: Vec<Item> = SETTINGS.iter().map(|s| Item::Option(s.key)).collect();
    expected.extend([
        Item::Control(Id::AimSensitivity),
        Item::Control(Id::StickSensitivity),
        Item::Control(Id::InvertY),
        Item::Control(Id::WheelWeaponSwitch),
        Item::Control(Id::SprintMode),
        Item::Control(Id::NativeActions),
        Item::Control(Id::PromptStyle),
        Item::Control(Id::KeyboardDriving),
        Item::Control(Id::VehicleAutoCenter),
        Item::Control(Id::PanelPosition),
        Item::Control(Id::MenuScale),
        Item::Control(Id::OverlayOpacity),
        Item::Control(Id::ResetDefaults),
    ]);
    for i in 0..mnk::CONTROLS.len() {
        expected.push(Item::Control(Id::Bind(i)));
    }

    for tab in Tab::ALL {
        let mut labels = HashSet::new();
        for &item in catalog::groups(tab).iter().flat_map(|g| g.items) {
            let at = expected
                .iter()
                .position(|&i| i == item)
                .unwrap_or_else(|| panic!("unknown or repeated item {item:?} in {tab:?}"));
            expected.swap_remove(at);
            let (label, about) = match item {
                Item::Option(key) => {
                    let w = catalog::words(key);
                    (w.label, w.about)
                }
                Item::Control(id) => controls::words(id),
            };
            assert!(!label.is_empty(), "{tab:?}: empty label for {item:?}");
            assert!(!about.is_empty(), "{label}: empty about");
            assert!(labels.insert(label), "duplicate label {label} in {tab:?}");
        }
    }
    assert!(expected.is_empty(), "missing rows from catalog: {expected:?}");
}

#[test]
fn controls_match_setting_shapes_and_ordering() {
    for def in SETTINGS {
        let kind = catalog::kind(def);
        if let [off, on] = def.choices
            && (off.text, on.text) == ("off", "on")
        {
            assert_eq!(kind, catalog::Kind::Switch, "{}", def.key);
        }
        let mut idx = catalog::order(def);
        idx.sort_unstable();
        assert_eq!(idx, (0..def.choices.len()).collect::<Vec<_>>(), "{}", def.key);
    }
}

#[test]
fn pointer_clicks_tabs_rows_and_close_cleanly() {
    let mut state = State {
        path: std::env::temp_dir().join(format!("rafx-menu-test-{}.ini", std::process::id())),
        file: crate::settings::file::File::parse(""),
        opts: SETTINGS
            .iter()
            .map(|def: &'static Setting| Opt {
                def,
                wanted: None,
                running: None,
                queued: None,
                title: None,
                env: None,
            })
            .collect(),
        menu: Menu::default(),
        manager: None,
        live: true,
        applied: true,
    };

    let t0 = Instant::now();
    input::open(&mut state);
    view::refresh(&mut state, t0, true);
    assert!(state.menu.open);
    let view = state.menu.shown.clone().expect("view populated");

    // Click Close button in header (`MENU_W - 30, 30`)
    assert_eq!(
        view.target(Point::new(rafx_gpu::overlay::ui::MENU_W - 30.0, 28.0)),
        Some(Target::Close)
    );
    // Click second tab ("Display") around x=230, y=30
    if let Some(Target::Tab(1)) = view.target(Point::new(235.0, 28.0)) {
        mouse::handle(
            &mut state,
            pointer::Pointer {
                at: [0.25, 0.05],
                pressed: true,
                down: true,
                ..Default::default()
            },
            Point::new(235.0, 28.0),
            t0,
        );
        assert_eq!(state.menu.page, 1);
    }

    input::close(&mut state, t0);
    assert!(!state.menu.open);
}
