//! All F10 tabs, sections, plain-English descriptions, dependencies, and choice labels.

use std::borrow::Cow;

use rafx_game::settings::{SETTINGS, Setting};

use crate::modules::gameinput::mnk;

use super::controls::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Graphics,
    Display,
    Controls,
    KeyBindings,
    Advanced,
}

impl Tab {
    pub(super) const ALL: [Tab; 5] = [
        Self::Graphics,
        Self::Display,
        Self::Controls,
        Self::KeyBindings,
        Self::Advanced,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Graphics => "Graphics",
            Self::Display => "Display",
            Self::Controls => "Controls",
            Self::KeyBindings => "Key bindings",
            Self::Advanced => "Advanced",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Option(&'static str),
    Control(Id),
}

pub(super) struct Group {
    pub title: &'static str,
    pub note: Option<&'static str>,
    pub major: bool,
    pub items: &'static [Item],
}

const fn group(title: &'static str, items: &'static [Item]) -> Group {
    Group { title, items, note: None, major: false }
}

pub(super) fn groups(tab: Tab) -> &'static [Group] {
    match tab {
        Tab::Graphics => &[IMAGE, SMOOTHNESS, DETAIL, EFFECTS],
        Tab::Display => &[SCREEN, BRIGHTNESS, CAMERA, OVERLAYS],
        Tab::Controls => CONTROLS,
        Tab::KeyBindings => BINDINGS,
        Tab::Advanced => &[RENDERING, OVERRIDES, SHADOWS, LIGHTING, WATER, TEXTURES, WORLD],
    }
}

const OVERRIDES: Group = Group {
    title: "Engine overrides",
    note: Some("Console settings that were never tested on PC. Some do nothing, and some can break the picture."),
    major: true,
    items: &[],
};

const CONTROLS: &[Group] = &[
    group(
        "Mouse",
        &[
            Item::Control(Id::AimSensitivity),
            Item::Control(Id::StickSensitivity),
            Item::Control(Id::InvertY),
            Item::Control(Id::WheelWeaponSwitch),
        ],
    ),
    group(
        "Keyboard",
        &[
            Item::Control(Id::SprintMode),
            Item::Control(Id::NativeActions),
            Item::Control(Id::PromptStyle),
        ],
    ),
    group(
        "Driving",
        &[
            Item::Control(Id::KeyboardDriving),
            Item::Control(Id::VehicleAutoCenter),
        ],
    ),
    CONTROLLER,
];

const fn bind(key: &str) -> Item {
    let mut i = 0;
    while i < mnk::CONTROLS.len() {
        let candidate = mnk::CONTROLS[i].key.as_bytes();
        if candidate.len() == key.len() {
            let mut j = 0;
            while j < key.len() && candidate[j] == key.as_bytes()[j] {
                j += 1;
            }
            if j == key.len() {
                return Item::Control(Id::Bind(i));
            }
        }
        i += 1;
    }
    panic!("unknown binding")
}

const BINDINGS: &[Group] = &[
    group(
        "On foot",
        &[
            bind("MoveUp"),
            bind("MoveDown"),
            bind("MoveLeft"),
            bind("MoveRight"),
            bind("A"),
            bind("X"),
            bind("LS"),
            bind("RS"),
            bind("Dive"),
            bind("Sprint"),
        ],
    ),
    group(
        "Combat",
        &[
            bind("RT"),
            bind("LT"),
            bind("B"),
            bind("LB"),
            bind("RB"),
            bind("QuickThrow"),
            bind("SwitchShoulder"),
            bind("Focus"),
        ],
    ),
    group(
        "Vehicles and aircraft",
        &[
            bind("Y"),
            bind("Handbrake"),
            bind("Headlights"),
            bind("VehicleAim"),
            bind("AircraftYawLeft"),
            bind("AircraftYawRight"),
        ],
    ),
    group(
        "Phone and menus",
        &[
            bind("DpadRight"),
            bind("DpadUp"),
            bind("View"),
            bind("Menu"),
            bind("DpadDown"),
            bind("DpadLeft"),
        ],
    ),
    group(
        "Minigames",
        &[
            bind("RightStickMouse"),
            bind("LookUp"),
            bind("LookDown"),
            bind("LookLeft"),
            bind("LookRight"),
        ],
    ),
    group("Defaults", &[Item::Control(Id::ResetDefaults)]),
];

pub(super) struct Words {
    pub label: &'static str,
    pub about: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Stepper,
    Switch,
    Slider,
    Fixed,
}

struct Entry {
    words: Words,
    kind: Kind,
    visible: fn(&dyn Fn(&str) -> f64) -> bool,
    descending: bool,
}

const fn row(label: &'static str, about: &'static str) -> Entry {
    Entry {
        words: Words { label, about },
        kind: Kind::Stepper,
        visible: |_| true,
        descending: false,
    }
}

impl Entry {
    const fn when(mut self, visible: fn(&dyn Fn(&str) -> f64) -> bool) -> Self {
        self.visible = visible;
        self
    }

    const fn slider(mut self) -> Self {
        self.kind = Kind::Slider;
        self
    }

    const fn reverse(mut self) -> Self {
        self.descending = true;
        self
    }
}

macro_rules! options {
    ($($group:ident($title:literal) { $($key:literal => $row:expr,)+ })+) => {
        $(#[allow(dead_code)] const $group: Group = group($title, &[$(Item::Option($key)),+]);)+

        fn entry(key: &str) -> Option<Entry> {
            match key {
                $($($key => Some(const { $row }),)+)+
                _ => None,
            }
        }
    };
}

options! {
    IMAGE("Image quality") {
        "upscaler" => row("Upscaling",
            "Rebuilds a sharp image from fewer pixels. TAAU is the game's own upscaler. DLSS needs an RTX GPU."),
        "upscaler_mode" => row("Upscaling mode",
            "Lower modes render fewer pixels for more FPS. Native renders at full resolution.")
            .when(|v| v("upscaler") > 0.0),
        "upscaler_sharpening" => row("Sharpness",
            "Raise it for crisper detail. Too high adds bright halos around edges.")
            .slider().when(|v| v("upscaler") > 0.0),
        "upscaler_sharpener" => row("Sharpening filter",
            "RCAS and NIS work with DLSS and FSR. CAS needs DLSS.")
            .when(|v| v("upscaler") > 0.0 && v("upscaler_sharpening") > 0.0),
        "ray_reconstruction" => row("Ray Reconstruction",
            "Uses DLSS to clean up noise in ray-traced reflections and shadows. Uses more VRAM."),
        "neural_rendering" => row("Neural rendering",
            "Compatibility flag preserved from benchmark configurations (off by default)."),
    }
    SMOOTHNESS("Smoothness and response") {
        "frame_generation" => row("Frame generation",
            "Adds frames for smoother motion. Needs DLSS, FSR or XeSS upscaling. Best above 40 base FPS."),
        "frame_generator" => row("Frame generation type",
            "DLSS works on RTX 40 and 50. FSR and XeSS support RTX 20/30 and AMD GPUs. XeSS applies after restart.")
            .when(|v| v("frame_generation") > 0.0),
        "reflex" => row("NVIDIA Reflex",
            "Makes the game react faster to your input. Boost also keeps the GPU clock higher."),
    }
    DETAIL("Detail") {
        "texture_detail" => row("Texture quality",
            "Lower this first if you run out of VRAM. Each step down halves streamed texture resolution.")
            .reverse(),
        "draw_scale" => row("Draw distance",
            "How far away objects and grass keep their detail. Lowering below 100% hides distant clutter.")
            .slider(),
        "crowd_density" => row("Pedestrian density",
            "Fewer pedestrians ease CPU and world-streaming load in crowded districts.")
            .slider(),
        "traffic_density" => row("Traffic density",
            "Fewer moving and parked vehicles ease CPU load in busy traffic areas.")
            .slider(),
    }
    EFFECTS("Effects") {
        "motion_blur" => row("Motion blur", "Blurs fast movement."),
        "depth_of_field" => row("Depth of field", "Blurs whatever is outside the camera's focus."),
        "vignette" => row("Vignette", "Darkens the corners of the screen."),
        "aim_vignette" => row("Aim and speed vignette", "Darkens the corners while you aim or drive fast."),
        "dark_edges" => row("Dark screen edges",
            "Darkens screen borders. Keep on if turning it off reveals dark halo edges."),
        "heat_haze" => row("Heat haze", "Shimmer above hot roads and engines."),
    }
    SCREEN("Screen") {
        "display_mode" => row("Display mode", "Alt+Enter switches between them while you play."),
        "resolution" => row("Resolution",
            "Locked at game startup. Change this in the launcher before you play."),
        "frame_rate" => row("Frame rate limit",
            "A steady lower limit can feel smoother than a frame rate that swings up and down."),
    }
    BRIGHTNESS("Brightness and HDR") {
        "gamma" => row("Gamma", "Higher values look darker.").slider().when(|v| v("hdr") == 0.0),
        "hdr" => row("HDR", "Turn on HDR in Windows display settings first."),
        "hdr_peak_brightness" => row("Peak brightness",
            "Set this to your display's maximum brightness in nits.")
            .slider().when(|v| v("hdr") > 0.0),
        "hdr_brightness" => row("Picture brightness", "Overall brightness in HDR.")
            .slider().when(|v| v("hdr") > 0.0),
        "hdr_black_level" => row("Black level", "Lower it for deeper blacks. Raise it if dark shadows crush.")
            .slider().when(|v| v("hdr") > 0.0),
        "hdr_paper_white" => row("HUD brightness", "Brightness of the HUD, menus, and these overlays.")
            .slider().when(|v| v("hdr") > 0.0),
    }
    CAMERA("Camera") {
        "first_person" => row("First-person view",
            "Experimental first-person camera on foot and in vehicles. F7 toggles it while playing."),
    }
    CONTROLLER("Controller") {
        "left_stick_sensitivity" => row("Left stick sensitivity",
            "Below 100% reduces movement speed and steering response at full tilt.").slider(),
        "left_stick_curve" => row("Left stick response", "Quadratic gives finer precision near center."),
        "right_stick_sensitivity" => row("Right stick sensitivity",
            "Below 100% lowers top camera turn speed.").slider(),
        "right_stick_curve" => row("Right stick response", "Quadratic gives finer aim precision near center."),
    }
    RENDERING("Rendering") {
        "scaling_mode" => row("Render scale", "Render resolution when upscaling is TAAU.")
            .slider().when(|v| v("upscaler") == 0.0),
        "taa" => row("Temporal anti-aliasing",
            "Smooths jagged edges across frames. Set to 0 to turn it off."),
        "motion_blur_limit" => row("Motion blur limit", "Longest streak length motion blur can draw.")
            .when(|v| v("motion_blur") > 0.0),
        "motion_blur_scale" => row("Motion blur strength", "Overall strength of motion blur.")
            .when(|v| v("motion_blur") > 0.0),
        "sync_interval" => row("Sync interval",
            "Display refreshes per frame. Applies only when Frame rate limit is unlocked."),
    }
    SHADOWS("Shadows and ray tracing") {
        "directional_shadow_quality" => row("Sun shadows", "Quality of the sun's shadows."),
        "local_shadow_quality" => row("Local light shadows", "Quality of shadows cast by nearby lights."),
        "rt_directional_shadows" => row("Ray-traced sun shadows", "Quality of ray-traced sun shadows."),
        "rt_local_shadows" => row("Ray-traced local shadows", "Quality of ray-traced nearby light shadows."),
        "rt_lod_light_shadows" => row("Ray-traced distant lights", "Ray tracing for distant light shadows."),
        "rt_dynamic_shadows" => row("Ray-traced moving shadows", "Ray tracing for moving object shadows."),
        "bvh_quality" => row("Ray-tracing detail", "BVH detail built for ray tracing through the scene."),
        "directional_screen_space_shadow_quality" => row("On-screen sun shadows", "Screen-space sun contact shadows."),
        "world_height_shadow_quality" => row("Terrain shadows", "Height-map shadows across large terrain."),
        "shadow_alpha_shadow_quality" => row("See-through shadows", "Shadows cast through foliage and fences."),
        "shadow_alpha_tinted_shadows" => row("Tinted shadows", "Lets translucent surfaces tint shadows."),
        "shadow_grass_shadows" => row("Grass shadows", "Shadows cast onto and by grass."),
        "shadow_long_shadows" => row("Long shadows", "Extended long shadows at low sun angles."),
        "shadow_particle_shadows" => row("Particle shadows", "Lets particles cast shadows."),
        "shadow_soft_shadows" => row("Soft shadows", "Softness of shadow penumbras."),
    }
    LIGHTING("Lighting and fog") {
        "global_illumination_quality" => row("Global illumination", "Quality of indirect bounced lighting."),
        "volumetrics_quality" => row("Fog and light shafts", "Volumetric fog and god-ray quality."),
        "lighting_quality" => row("Lighting", "Overall scene lighting detail."),
        "volumetrics_lighting_quality" => row("Fog lighting", "Lighting accuracy inside volumetric fog."),
        "volumetrics_raymarch_resolution_unclamped" => row("Uncapped fog resolution", "Removes volumetric march cap."),
        "alpha_transmission" => row("Light through thin surfaces", "Translucency on leaves and fabrics."),
        "subsurface_scatter_quality" => row("Subsurface scattering", "Soft light scatter inside skin and foliage."),
        "lens_flares_screen_res_div_exponent" => row("Lens flare resolution", "Resolution divisor for lens flares.")
            .reverse(),
        "timecycle_quality" => row("Time of day", "Atmosphere and time-of-day grading detail."),
    }
    WATER("Water and reflections") {
        "water_quality" => row("Water", "Overall water rendering quality."),
        "reflection_quality" => row("Reflections", "Reflections quality across glossy surfaces."),
        "mirror_quality" => row("Mirrors", "Clarity of planar mirrors."),
        "water_lighting_quality" => row("Water lighting", "Refraction and subsurface water lighting."),
        "water_reflection_res_x" => row("Water reflection width", "Horizontal water reflection buffer size."),
        "water_reflection_res_y" => row("Water reflection height", "Vertical water reflection buffer size."),
        "water_reflection_ssr" => row("Water screen-space refl.", "Screen-space reflections on water."),
        "water_simulation_quality" => row("Water movement", "Wave physics simulation detail."),
        "water_surface_wave_sim_quality" => row("Surface waves", "Ripples and surface wave detail."),
        "water_tessellation_quality" => row("Water tessellation", "Geometric water surface subdivision."),
        "ssro_sample_count" => row("Screen-space samples", "Samples per pixel for screen-space shading."),
    }
    TEXTURES("Textures and distance") {
        "grass_lod" => row("Grass distance", "How far away grass keeps detail.").slider(),
        "lod_scale" => row("Object distance", "How far away objects keep detail.").slider(),
        "tex_lod_scale_global" => row("Texture distance", "Global distance scale before textures drop mip levels.")
            .slider(),
        "tex_lod_scale_mat_high" => row("High-detail material dist.", "Texture distance for high materials.")
            .slider(),
        "tex_lod_scale_mat_med" => row("Med-detail material dist.", "Texture distance for medium materials.")
            .slider(),
        "tex_lod_scale_mat_low" => row("Low-detail material dist.", "Texture distance for low materials.")
            .slider(),
        "tex_lod_scale_buildings" => row("Building texture distance", "Texture distance for buildings.").slider(),
        "tex_lod_scale_objects" => row("Object texture distance", "Texture distance for props.").slider(),
        "tex_lod_scale_hd" => row("Detailed model tex. dist.", "Texture distance for HD models.").slider(),
        "tex_lod_scale_orphan_hd" => row("Standalone HD tex. dist.", "Distance for standalone HD assets.").slider(),
        "tex_lod_scale_lod" => row("Distant model textures", "Texture distance on far LODs.").slider(),
        "tex_lod_scale_slod1" => row("Far textures tier 1", "Super-LOD level 1 texture distance.").slider(),
        "tex_lod_scale_slod2" => row("Far textures tier 2", "Super-LOD level 2 texture distance.").slider(),
        "tex_lod_scale_slod3" => row("Far textures tier 3", "Super-LOD level 3 texture distance.").slider(),
        "tex_lod_scale_slod4" => row("Far textures tier 4", "Super-LOD level 4 texture distance.").slider(),
        "texture_quality" => row("Engine texture quality", "Legacy engine slot; unused by streamer."),
        "texture_streaming_quality" => row("Texture streaming", "Texture pool upload aggressiveness."),
        "max_tex_upgrades_per_frame" => row("Texture upgrades / frame", "Max mip upgrades scheduled per frame."),
        "manual_mip_bias" => row("Texture detail bias", "Negative sharpens textures; positive softens.").reverse(),
        "decoration_resolution_shift" => row("Decoration resolution", "Mip shift on decals and details.").reverse(),
        "small_cull_threshold" => row("Small object cutoff", "Lower keeps smaller objects visible at range.")
            .reverse(),
        "imposter_quality" => row("Imposter quality", "Flat billboard stand-ins far away."),
        "sharpen_intensity" => row("Engine sharpening", "Legacy post-sharpen field.").slider(),
    }
    WORLD("World, vehicles and people") {
        "particle_quality" => row("Particles", "Smoke, sparks, and volumetric debris quality."),
        "tree_quality" => row("Trees", "Foliage shader and canopy detail."),
        "vehicle_hd_count" => row("High-detail vehicles", "Max nearby vehicles rendered in full HD.")
            .slider(),
        "vehicle_lod_bias" => row("Vehicle detail bias", "Vehicle mesh LOD bias."),
        "vehicle_max_texture_quality" => row("Vehicle texture limit", "Max texture quality for vehicles."),
        "damage_models_enabled" => row("Damage models", "Deformation and damage meshes on vehicles."),
        "ped_max_texture_quality" => row("Character texture limit", "Max texture quality for characters."),
        "ped_prop_max_texture_quality" => row("Accessory texture limit", "Max texture quality for ped props."),
        "weapon_max_texture_quality" => row("Weapon texture limit", "Max texture quality for weapons."),
        "hair_gpu_memory_budget" => row("Hair memory budget", "GPU pool reserved for strand hair."),
        "hair_simulation_quality" => row("Hair movement", "Physics simulation detail on hair."),
        "fur_display_quality" => row("Fur", "Shell fur detail on characters and creatures."),
        "tree_tessellation_enabled" => row("Extra tree geometry", "Subdivides bark and branches cleanly."),
        "tessellation" => row("Surface detail", "Geometric surface tessellation."),
        "pom_quality" => row("Surface depth", "Parallax occlusion relief on flat textures."),
        "decal_quality" => row("Decals", "Tire marks, bullet impacts, and surface decals."),
        "deepsurface_quality" => row("Snow, mud and sand", "Deformable ground trail quality."),
        "map_msaa" => row("Smooth map edges", "Multisampling on the vector pause map."),
        "vrs_enabled" => row("Variable-rate shading", "Allows tier-2 VRS where beneficial."),
        "async_compute_enabled" => row("Asynchronous compute", "Schedules async compute workloads on GPU."),
        "transfer_queues_enabled" => row("Transfer queues", "Lets the title use DMA transfer queues."),
        "desired_fps" => row("Desired frame rate", "Secondary target field left in settings struct."),
        "graphics_quality_preset" => row("Engine graphics preset", "Legacy preset index."),
    }
    OVERLAYS_OPT("Perf overlay options") {
        "panel_scale" => row("Performance overlay size",
            "Size of the F9 overlay. Large sizes automatically scale to fit.").slider(),
        "perf_alerts" => row("Perf alerts",
            "Auto warns only when VRAM, memory or shader compiling limits FPS. Always keeps the top bar on."),
    }
}

const OVERLAYS: Group = Group {
    title: "Overlays",
    note: None,
    major: false,
    items: &[
        Item::Option("panel_scale"),
        Item::Control(Id::PanelPosition),
        Item::Control(Id::MenuScale),
        Item::Control(Id::OverlayOpacity),
        Item::Option("perf_alerts"),
    ],
};

pub(super) fn words(key: &str) -> Words {
    if let Some(e) = entry(key) {
        return e.words;
    }
    match SETTINGS.iter().find(|s| s.key == key) {
        Some(s) => Words { label: s.label, about: s.about },
        None => Words { label: "", about: "" },
    }
}

pub(super) fn choice(key: &str, text: &'static str) -> Cow<'static, str> {
    Cow::Borrowed(match (key, text) {
        ("upscaler", "off") => "TAAU",
        ("upscaler_sharpening", "1") => "1.0",
        ("texture_detail", "1 level down") => "Half",
        ("texture_detail", "2 levels down") => "Quarter",
        ("decoration_resolution_shift" | "lens_flares_screen_res_div_exponent", shift) => match shift {
            "0" => "Full",
            "1" => "Half",
            "2" => "Quarter",
            "3" => "1/8",
            "4" => "1/16",
            _ => shift,
        },
        ("resolution", _) => return text.replace('x', "×").into(),
        ("hdr_peak_brightness" | "hdr_paper_white", _) => return format!("{text} nits").into(),
        (_, "dlss") => "DLSS",
        (_, "fsr") => "FSR",
        (_, "xess") => "XeSS",
        (_, "rcas") => "RCAS",
        (_, "cas") => "CAS",
        (_, "nis") => "NIS",
        (_, "off") => "Off",
        (_, "on") => "On",
        (_, "uncapped") => "Uncapped",
        (_, "boost") => "Boost",
        (_, "full") => "Full",
        (_, "native") => "Native",
        (_, "ultra quality") => "Ultra quality",
        (_, "quality") => "Quality",
        (_, "balanced") => "Balanced",
        (_, "performance") => "Performance",
        (_, "ultra performance") => "Ultra performance",
        (_, "borderless") => "Borderless",
        (_, "windowed") => "Windowed",
        (_, "linear") => "Linear",
        (_, "quadratic") => "Quadratic",
        (_, "auto") => "Auto",
        (_, "always") => "Always",
        (_, "low") => "Low",
        (_, "medium") => "Medium",
        (_, "high") => "High",
        (_, "ultra") => "Ultra",
        _ => text,
    })
}

pub(super) fn kind(def: &Setting) -> Kind {
    match def.choices {
        _ if def.key == "resolution" => Kind::Fixed,
        [a, b] if (a.text, b.text) == ("off", "on") => Kind::Switch,
        choices
            if choices.len() > 2
                && (choices.iter().all(|c| c.text.ends_with('%'))
                    || matches!(
                        def.key,
                        "gamma"
                            | "hdr_peak_brightness"
                            | "hdr_brightness"
                            | "hdr_black_level"
                            | "hdr_paper_white"
                            | "scaling_mode"
                            | "upscaler_sharpening"
                    )) =>
        {
            Kind::Slider
        }
        _ => Kind::Stepper,
    }
}

pub(super) fn order(def: &Setting) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..def.choices.len()).collect();
    if def.key == "perf_alerts" {
        indices = vec![2, 0, 1]; // off, auto, always (note indices match PERF_ALERTS order: [auto=0, always=1, off=2])
        if def.choices.len() == 3 {
            let mut sorted: Vec<usize> = vec![
                def.choices.iter().position(|c| c.text == "off").unwrap_or(0),
                def.choices.iter().position(|c| c.text == "auto").unwrap_or(1),
                def.choices.iter().position(|c| c.text == "always").unwrap_or(2),
            ];
            sorted.dedup();
            return sorted;
        }
    }
    if entry(def.key).is_some_and(|e| e.descending) {
        indices.reverse();
    }
    indices
}

pub(super) fn relevant(key: &str, read: &dyn Fn(&str) -> f64) -> bool {
    entry(key).is_none_or(|e| (e.visible)(read))
}
