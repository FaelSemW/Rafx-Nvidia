//! Mouse, keyboard, gamepad, live overlay settings, and key bindings in F10.

use std::path::PathBuf;

use rafx_gpu::overlay::ui::Control;

use crate::modules::gameinput::mnk;
use crate::settings::panels;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Id {
    AimSensitivity,
    StickSensitivity,
    InvertY,
    SprintMode,
    KeyboardDriving,
    VehicleAutoCenter,
    NativeActions,
    WheelWeaponSwitch,
    PromptStyle,
    PanelPosition,
    MenuScale,
    OverlayOpacity,
    Bind(usize),
    ResetDefaults,
}

type Save = Result<PathBuf, String>;

enum Field {
    Slider {
        steps: &'static [f32],
        decimals: usize,
        default: f32,
        get: fn() -> f32,
        set: fn(f32) -> Save,
    },
    Switch {
        default: bool,
        get: fn() -> bool,
        set: fn(bool) -> Save,
    },
    Stepper {
        names: &'static [&'static str],
        default: fn() -> usize,
        get: fn() -> usize,
        set: fn(usize) -> Save,
    },
    Key(Option<&'static mnk::ControlMeta>),
    Reset,
}

const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0032, 0.0040, 0.0050,
    0.0065, 0.0080,
];
const STICK_SENS_STEPS: &[f32] = &[
    0.060, 0.090, 0.120, 0.150, 0.180, 0.220, 0.260, 0.300, 0.350, 0.420, 0.500, 0.620, 0.780,
    1.000,
];
const MENU_SCALE_STEPS: &[f32] = &[75.0, 80.0, 85.0, 90.0, 95.0, 100.0, 105.0, 110.0, 115.0];
const OPACITY_STEPS: &[f32] = &[
    40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0,
];

const SPRINT_MODES: &[&str] = &["Tap A", "Hold A", "Click stick", "Hold stick"];
const AUTO_CENTER_MODES: &[&str] = &["Off", "Auto", "On"];
const PROMPT_MODES: &[&str] = &["Auto", "Keyboard & Mouse", "Xbox", "PlayStation"];
const CORNER_NAMES: &[&str] = &["Top left", "Top right", "Bottom left", "Bottom right"];

fn entry(id: Id) -> (&'static str, &'static str, Field) {
    match id {
        Id::AimSensitivity => (
            "Mouse aim sensitivity",
            "Radians rotated per mouse count. Also adjustable live with [ and ].",
            Field::Slider {
                steps: AIM_SENS_STEPS,
                decimals: 4,
                default: 0.0015,
                get: mnk::aim_sensitivity,
                set: mnk::set_aim_sensitivity,
            },
        ),
        Id::StickSensitivity => (
            "Stick-mode sensitivity",
            "Turn strength when emulated right-stick mode is active (NativeAim=0 or Alt minigames).",
            Field::Slider {
                steps: STICK_SENS_STEPS,
                decimals: 3,
                default: 0.220,
                get: mnk::stick_sensitivity,
                set: mnk::set_stick_sensitivity,
            },
        ),
        Id::InvertY => (
            "Invert Y-axis",
            "Reverses vertical camera movement for mouse look.",
            Field::Switch {
                default: false,
                get: mnk::invert_y,
                set: mnk::set_invert_y,
            },
        ),
        Id::SprintMode => (
            "Sprint key behavior",
            "How the optional Sprint binding activates sprinting while moving.",
            Field::Stepper {
                names: SPRINT_MODES,
                default: || 0,
                get: || mnk::sprint_mode() as usize,
                set: |i| mnk::set_sprint_mode(mnk::SprintMode::ALL[i]),
            },
        ),
        Id::KeyboardDriving => (
            "Keyboard driving",
            "Uses W/S/Space/A/D for gas, brake/reverse, handbrake, and steering in vehicles.",
            Field::Switch {
                default: true,
                get: mnk::keyboard_driving_setting,
                set: mnk::set_keyboard_driving,
            },
        ),
        Id::VehicleAutoCenter => (
            "Vehicle camera auto-center",
            "Auto pauses centering for 1.5s after moving your mouse. Cycle live with F8.",
            Field::Stepper {
                names: AUTO_CENTER_MODES,
                default: || crate::vehicle::AutoCenterMode::Auto as usize,
                get: || mnk::vehicle_auto_center_mode() as usize,
                set: |i| {
                    let mode = crate::vehicle::AutoCenterMode::from_u8(i as u8);
                    mnk::set_vehicle_auto_center_mode(mode)
                },
            },
        ),
        Id::NativeActions => (
            "Native PC actions",
            "Enables dedicated Headlights, Quick Throw, Switch Shoulder, Dive, and Vehicle Aim keys.",
            Field::Switch {
                default: true,
                get: mnk::native_actions_enabled,
                set: mnk::set_native_actions_enabled,
            },
        ),
        Id::WheelWeaponSwitch => (
            "Mouse wheel weapon switch",
            "Scroll the wheel while on foot to open and cycle the weapon wheel cleanly.",
            Field::Switch {
                default: true,
                get: mnk::wheel_weapon_switch_enabled,
                set: mnk::set_wheel_weapon_switch_enabled,
            },
        ),
        Id::PromptStyle => (
            "Button icons",
            "Auto detects keyboard/mouse, Xbox, or PlayStation controllers instantly without restart.",
            Field::Stepper {
                names: PROMPT_MODES,
                default: || 0,
                get: || mnk::prompt_mode() as usize,
                set: |i| mnk::set_prompt_mode(mnk::PromptMode::ALL[i]),
            },
        ),
        Id::PanelPosition => (
            "Performance overlay position",
            "Which corner of the screen renders the F9 performance overlay.",
            Field::Stepper {
                names: CORNER_NAMES,
                default: panels::default_position_index,
                get: panels::position_index,
                set: |i| {
                    panels::set_position_index(i);
                    Ok(PathBuf::new())
                },
            },
        ),
        Id::MenuScale => (
            "Settings menu size",
            "Resizes this F10 window and its text cleanly around the screen center.",
            Field::Slider {
                steps: MENU_SCALE_STEPS,
                decimals: 0,
                default: 100.0,
                get: || MENU_SCALE_STEPS[panels::menu_scale_index()],
                set: |v| {
                    let idx = MENU_SCALE_STEPS
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| (*a - v).abs().total_cmp(&(*b - v).abs()))
                        .map_or(5, |(i, _)| i);
                    panels::set_menu_scale_index(idx);
                    Ok(PathBuf::new())
                },
            },
        ),
        Id::OverlayOpacity => (
            "Overlay opacity",
            "Controls backdrop translucency for F9, F10, and top alerts while keeping text solid.",
            Field::Slider {
                steps: OPACITY_STEPS,
                decimals: 0,
                default: 85.0,
                get: || OPACITY_STEPS[panels::opacity_index()],
                set: |v| {
                    let idx = OPACITY_STEPS
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| (*a - v).abs().total_cmp(&(*b - v).abs()))
                        .map_or(9, |(i, _)| i);
                    panels::set_opacity_index(idx);
                    Ok(PathBuf::new())
                },
            },
        ),
        Id::Bind(i) => match mnk::CONTROLS.get(i) {
            Some(meta) => (meta.label, meta.about, Field::Key(Some(meta))),
            None => ("Unknown control", "", Field::Key(None)),
        },
        Id::ResetDefaults => (
            "Reset all controls to defaults",
            "Writes built-in bindings.ini defaults and clears every custom keyboard/mouse change.",
            Field::Reset,
        ),
    }
}

pub(super) fn words(id: Id) -> (&'static str, &'static str) {
    let (label, about, _) = entry(id);
    (label, about)
}

pub(super) fn is_overlay_pref(id: Id) -> bool {
    matches!(id, Id::PanelPosition | Id::MenuScale | Id::OverlayOpacity)
}

pub(super) fn is_bind(id: Id) -> Option<usize> {
    match id {
        Id::Bind(i) => Some(i),
        _ => None,
    }
}

pub(super) fn is_reset_all(id: Id) -> bool {
    id == Id::ResetDefaults
}

pub(super) fn fixed(id: Id) -> Option<(&'static str, &'static str)> {
    if id != Id::PromptStyle {
        return None;
    }
    let mode = mnk::PromptMode::from_env()?;
    let Field::Stepper { names, .. } = entry(id).2 else {
        return None;
    };
    Some(("RAFX_PROMPTS", names[mode as usize]))
}

fn nearest(steps: &[f32], value: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - value).abs().total_cmp(&(*b - value).abs()))
        .map_or(0, |(i, _)| i)
}

pub(super) fn index(id: Id) -> usize {
    match entry(id).2 {
        Field::Slider { steps, get, .. } => nearest(steps, get()),
        Field::Switch { get, .. } => usize::from(get()),
        Field::Stepper { get, .. } => get(),
        Field::Key(_) | Field::Reset => 0,
    }
}

pub(super) fn count(id: Id) -> usize {
    match entry(id).2 {
        Field::Slider { steps, .. } => steps.len(),
        Field::Switch { .. } => 2,
        Field::Stepper { names, .. } => names.len(),
        Field::Key(_) | Field::Reset => 0,
    }
}

pub(super) fn control(id: Id, shown: Option<usize>, listening: bool) -> Control {
    match entry(id).2 {
        Field::Slider { steps, decimals, get, .. } => {
            let value = shown.and_then(|i| steps.get(i).copied()).unwrap_or_else(get);
            let i = nearest(steps, value);
            let fraction = i as f32 / (steps.len() - 1).max(1) as f32;
            let text = if id == Id::MenuScale || id == Id::OverlayOpacity {
                format!("{value:.0}%")
            } else if (value - steps[i]).abs() < 1e-6 {
                format!("{value:.decimals$}")
            } else {
                format!("{value:.6}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            };
            Control::Slider { value: text, fraction }
        }
        Field::Switch { get, .. } => Control::Switch(shown.map_or_else(get, |i| i != 0)),
        Field::Stepper { names, get, .. } => {
            let idx = shown.unwrap_or_else(get).min(names.len() - 1);
            Control::Stepper {
                value: names[idx].to_owned(),
                index: idx,
                count: names.len(),
            }
        }
        Field::Key(meta) => {
            let text = if listening {
                "Press a key".to_owned()
            } else {
                meta.map_or_else(String::new, |m| mnk::format_binding(m.key))
            };
            Control::Key { text, listening }
        }
        Field::Reset => Control::Button("Reset".to_owned()),
    }
}

fn default_key(meta: &mnk::ControlMeta) -> &'static str {
    if meta.default_text == "none" {
        "(unbound)"
    } else {
        meta.default_text
    }
}

pub(super) fn default_text(id: Id) -> String {
    match entry(id).2 {
        Field::Slider { default, decimals, .. } => {
            if id == Id::MenuScale || id == Id::OverlayOpacity {
                format!("{default:.0}%")
            } else {
                format!("{default:.decimals$}")
            }
        }
        Field::Switch { default, .. } => if default { "On" } else { "Off" }.to_owned(),
        Field::Stepper { default, names, .. } => names[default().min(names.len() - 1)].to_owned(),
        Field::Key(Some(meta)) => default_key(meta).to_owned(),
        Field::Key(None) | Field::Reset => String::new(),
    }
}

pub(super) fn is_default(id: Id) -> bool {
    if !is_overlay_pref(id) && !mnk::enabled() {
        return true;
    }
    match entry(id).2 {
        Field::Slider { default, get, .. } => {
            if id == Id::MenuScale {
                return panels::menu_scale_index() == panels::default_menu_scale_index();
            }
            if id == Id::OverlayOpacity {
                return panels::opacity_index() == panels::default_opacity_index();
            }
            (get() - default).abs() < 1e-6
        }
        Field::Switch { default, get, .. } => get() == default,
        Field::Stepper { default, get, .. } => get() == default(),
        Field::Key(Some(meta)) => mnk::format_binding(meta.key) == default_key(meta),
        Field::Key(None) | Field::Reset => true,
    }
}

pub(super) fn active() -> Result<(), &'static str> {
    mnk::enabled().then_some(()).ok_or("Keyboard and mouse controls are off.")
}

fn save(id: Id, edit: impl FnOnce() -> Save) -> Result<(), String> {
    if fixed(id).is_some() {
        return Err("The environment fixes this value.".into());
    }
    if !is_overlay_pref(id)
        && let Err(reason) = active()
    {
        tracing::warn!(?id, reason, "mouse and keyboard controls unavailable");
        return Err(reason.to_owned());
    }
    edit().map(|_| ()).map_err(|error| {
        tracing::warn!(?id, %error, file = ?mnk::bindings_path(), "could not save mouse and keyboard controls");
        "Could not save the change to bindings.ini.".to_owned()
    })
}

pub(super) fn apply(id: Id, index: usize) -> Result<(), String> {
    save(id, || match entry(id).2 {
        Field::Slider { steps, set, .. } if index < steps.len() => set(steps[index]),
        Field::Switch { set, .. } if index < 2 => set(index != 0),
        Field::Stepper { names, set, .. } if index < names.len() => set(index),
        _ => Err(format!("invalid step {index}")),
    })
}

pub(super) fn reset(id: Id) -> Result<(), String> {
    save(id, || match entry(id).2 {
        Field::Slider { default, set, .. } => {
            if id == Id::MenuScale {
                panels::set_menu_scale_index(panels::default_menu_scale_index());
                return Ok(PathBuf::new());
            }
            if id == Id::OverlayOpacity {
                panels::set_opacity_index(panels::default_opacity_index());
                return Ok(PathBuf::new());
            }
            set(default)
        }
        Field::Switch { default, set, .. } => set(default),
        Field::Stepper { default, set, .. } => set(default()),
        Field::Key(Some(meta)) => mnk::reset_binding(meta),
        Field::Key(None) => Err("unknown key binding".to_owned()),
        Field::Reset => mnk::reset_defaults(),
    })
}

pub(super) fn bind(id: usize, vk: Option<u8>) -> Result<(), String> {
    save(Id::Bind(id), || {
        let meta = mnk::CONTROLS.get(id).ok_or("unknown key binding")?;
        mnk::set_binding(meta.key, vk)
    })
}
