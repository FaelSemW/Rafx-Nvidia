//! Parser, editor, presets, and catalog for `<data>/<TITLE_ID>/settings.ini`
//! and canonical `bindings.ini` so every F10 setting and keybind can be
//! configured in the launcher before starting the game.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::i18n::{Language, tr};
use crate::settings::{self, InputKind, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InGameTab {
    Display,
    Graphics,
    Controls,
    Keybinds,
    Engine,
}

impl InGameTab {
    pub const ALL: [Self; 5] = [
        Self::Display,
        Self::Graphics,
        Self::Controls,
        Self::Keybinds,
        Self::Engine,
    ];

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Display => tr(lang, "Tela & Upscaler", "Display & Upscaler"),
            Self::Graphics => tr(lang, "Gráficos & Mundo", "Graphics & World"),
            Self::Controls => tr(lang, "Controles & Câmera", "Controls & Camera"),
            Self::Keybinds => tr(lang, "Teclas (M&K)", "Key bindings"),
            Self::Engine => tr(lang, "Engine (Avançado)", "Engine overrides"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IniSection {
    Picture,
    Untested,
}

impl IniSection {
    pub fn header(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::Untested => "untested",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectTiming {
    Now,
    Reset,
    Start,
}

impl EffectTiming {
    pub fn badge(self, lang: Language) -> &'static str {
        match self {
            Self::Now => tr(lang, "Ao vivo", "Live"),
            Self::Reset => tr(lang, "Requer reset frame", "Frame reset"),
            Self::Start => tr(lang, "Ao reiniciar", "Restart"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SettingMeta {
    pub key: &'static str,
    pub section: IniSection,
    pub tab: InGameTab,
    pub label: &'static str,
    pub about: &'static str,
    pub choices: &'static [&'static str],
    pub timing: EffectTiming,
    pub env_override: Option<&'static str>,
}

const SWITCH: &[&str] = &["off", "on"];
const QUALITY: &[&str] = &["low", "medium", "high", "ultra"];
const HDR_PEAKS: &[&str] = &[
    "400", "500", "600", "700", "800", "900", "1000", "1100", "1200", "1300", "1400", "1500",
    "1600", "1700", "1800", "1900", "2000", "2500", "3000", "4000",
];
const HDR_LEVELS: &[&str] = &[
    "0", "5", "10", "15", "20", "25", "30", "35", "40", "45", "50", "55", "60", "65", "70", "75",
    "80", "85", "90", "95", "100",
];
const HDR_WHITE: &[&str] = &["80", "100", "120", "150", "180", "203", "250", "300", "400", "500"];
const DRAW_SCALES: &[&str] = &[
    "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%", "125%", "150%",
];
const DENSITY_SCALES: &[&str] = &[
    "0%", "10%", "25%", "40%", "50%", "65%", "75%", "85%", "100%", "125%", "150%",
];
const STICK_SCALES: &[&str] = &[
    "25%", "50%", "60%", "70%", "80%", "90%", "100%", "110%", "120%", "130%", "140%", "150%",
    "175%", "200%",
];
const STICK_CURVES: &[&str] = &["linear", "quadratic"];
const SHARPEN_STEPS: &[&str] = &[
    "off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1",
];
const ZERO_TO_THREE: &[&str] = &["0", "1", "2", "3"];
const ZERO_TO_FOUR: &[&str] = &["0", "1", "2", "3", "4"];
const SCALE_STD: &[&str] = &["0.25", "0.5", "0.75", "1", "1.5", "2", "4"];
const GAMMA_STEPS: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
    "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30",
];

const fn pic(
    key: &'static str,
    tab: InGameTab,
    label: &'static str,
    about: &'static str,
    choices: &'static [&'static str],
    timing: EffectTiming,
    env_override: Option<&'static str>,
) -> SettingMeta {
    SettingMeta {
        key,
        section: IniSection::Picture,
        tab,
        label,
        about,
        choices,
        timing,
        env_override,
    }
}

const fn eng(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    choices: &'static [&'static str],
    timing: EffectTiming,
) -> SettingMeta {
    SettingMeta {
        key,
        section: IniSection::Untested,
        tab: InGameTab::Engine,
        label,
        about,
        choices,
        timing,
        env_override: None,
    }
}

/// Complete catalog matching `crates/rafx-game/src/settings.rs` (`SETTINGS`).
pub const GAME_SETTINGS: &[SettingMeta] = &[
    // --- Display & Upscaler -------------------------------------------------
    pic("display_mode", InGameTab::Display, "Window mode", "Borderless fullscreen or movable window (Alt+Enter toggles).", &["borderless", "windowed"], EffectTiming::Now, Some("RAFX_DISPLAY_MODE")),
    pic("hdr", InGameTab::Display, "HDR10", "HDR10 BT.2020 PQ output (requires Windows HDR enabled).", SWITCH, EffectTiming::Start, Some("RAFX_HDR")),
    pic("hdr_peak_brightness", InGameTab::Display, "HDR peak brightness", "Peak highlights brightness in nits (default 1000).", HDR_PEAKS, EffectTiming::Now, None),
    pic("hdr_black_level", InGameTab::Display, "HDR black level", "Shadow darkness curve in HDR (default 50).", HDR_LEVELS, EffectTiming::Now, None),
    pic("hdr_brightness", InGameTab::Display, "HDR brightness", "Overall picture brightness in HDR (default 50).", HDR_LEVELS, EffectTiming::Now, None),
    pic("hdr_paper_white", InGameTab::Display, "HDR HUD brightness", "Brightness of HUD, menus, and overlays in HDR in nits (default 150).", HDR_WHITE, EffectTiming::Now, Some("RAFX_HDR_PAPER_WHITE")),
    pic("frame_rate", InGameTab::Display, "Frame-rate cap", "Target FPS cap and game clock step.", &["20", "30", "40", "60"], EffectTiming::Now, Some("RAFX_FRAME_RATE")),
    pic("sync_interval", InGameTab::Display, "Sync interval", "Display refresh divisor when FPS cap is 0.", &["1", "2", "3", "4"], EffectTiming::Reset, None),
    pic("upscaler", InGameTab::Display, "Upscaler", "NVIDIA DLSS, AMD FSR, Intel XeSS, or title default.", &["off", "dlss", "fsr", "xess"], EffectTiming::Reset, Some("RAFX_UPSCALER")),
    pic("upscaler_mode", InGameTab::Display, "Upscaler mode", "Internal render scale for DLSS / FSR / XeSS.", &["native", "ultra quality", "quality", "balanced", "performance", "ultra performance"], EffectTiming::Reset, Some("RAFX_UPSCALER_SCALE")),
    pic("upscaler_sharpening", InGameTab::Display, "Upscaler sharpening", "Sharpening strength from off to 1.0.", SHARPEN_STEPS, EffectTiming::Now, Some("RAFX_SHARPENING")),
    pic("upscaler_sharpener", InGameTab::Display, "DLSS sharpener", "Sharpening filter for DLSS: RCAS (default) or CAS.", &["rcas", "cas"], EffectTiming::Now, Some("RAFX_SHARPENER")),
    pic("ray_reconstruction", InGameTab::Display, "Ray Reconstruction", "DLSS RR denoiser (requires nvngx_dlssd.dll).", SWITCH, EffectTiming::Now, Some("RAFX_RR")),
    pic("frame_generation", InGameTab::Display, "Frame generation", "Generated frames multiplier (requires DLSS, FSR, or XeSS).", &["off", "2x", "3x", "4x"], EffectTiming::Now, Some("RAFX_FRAME_GENERATION")),
    pic("frame_generator", InGameTab::Display, "Frame generator", "Backend generating intermediate frames.", &["dlss", "fsr", "xess"], EffectTiming::Now, Some("RAFX_FRAME_GENERATOR")),
    pic("reflex", InGameTab::Display, "NVIDIA Reflex", "Low-latency synchronization on NVIDIA GPUs.", &["off", "on", "boost"], EffectTiming::Now, Some("RAFX_REFLEX")),
    pic("gamma", InGameTab::Display, "Gamma", "Output gamma curve index (15 = 2.4 default).", GAMMA_STEPS, EffectTiming::Now, None),
    pic("panel_scale", InGameTab::Display, "Performance overlay size", "Size of the F9 overlay (50% to 175%).", &["50%", "75%", "100%", "125%", "150%", "175%"], EffectTiming::Now, None),
    pic("perf_alerts", InGameTab::Display, "Perf alerts (Top banner)", "Controls the top bottleneck alert banner (e.g. VRAM over budget, compiling shaders). off hides it completely.", &["auto", "always", "off"], EffectTiming::Now, Some("RAFX_PERF_ALERTS")),

    // --- Graphics & World ---------------------------------------------------
    pic("texture_detail", InGameTab::Graphics, "Texture detail", "Lower streamed texture resolution to save VRAM.", &["full", "1 level down", "2 levels down"], EffectTiming::Now, Some("RAFX_TEXTURE_DETAIL")),
    pic("draw_scale", InGameTab::Graphics, "Draw distance scale", "Composite detail distance & small-object culling multiplier.", DRAW_SCALES, EffectTiming::Now, Some("RAFX_DRAW_SCALE")),
    pic("crowd_density", InGameTab::Graphics, "Crowd density", "Ambient pedestrian & scenario density multiplier.", DENSITY_SCALES, EffectTiming::Now, Some("RAFX_CROWD_DENSITY")),
    pic("traffic_density", InGameTab::Graphics, "Traffic density", "Road & parked vehicle spawn density multiplier.", DENSITY_SCALES, EffectTiming::Now, Some("RAFX_TRAFFIC_DENSITY")),
    pic("scaling_mode", InGameTab::Graphics, "Render scale (title's)", "Title's native scaling ratio when external upscalers are off.", &["1/1", "1/2", "2/3", "3/4", "4/5", "5/6", "7/8", "9/10", "11/12", "14/15", "29/30"], EffectTiming::Reset, None),
    pic("taa", InGameTab::Graphics, "Temporal anti-aliasing", "Title TAA level (0 off, 1 default, 2 high).", &["0", "1", "2"], EffectTiming::Reset, None),
    pic("motion_blur", InGameTab::Graphics, "Motion blur", "Enable or disable motion blur.", SWITCH, EffectTiming::Reset, None),
    pic("motion_blur_limit", InGameTab::Graphics, "Motion blur limit", "Maximum motion blur sample length (default 16).", &["4", "8", "12", "16", "24", "32"], EffectTiming::Now, None),
    pic("motion_blur_scale", InGameTab::Graphics, "Motion blur scale", "Motion blur intensity multiplier (default 1).", &["0.25", "0.5", "0.75", "1", "1.5", "2"], EffectTiming::Now, None),
    pic("first_person", InGameTab::Graphics, "First-person view", "Experimental first-person view (F7 also toggles live).", SWITCH, EffectTiming::Now, Some("RAFX_FIRST_PERSON")),
    pic("depth_of_field", InGameTab::Graphics, "Depth of field", "Keep camera depth-of-field blur.", SWITCH, EffectTiming::Start, Some("RAFX_DEPTH_OF_FIELD")),
    pic("vignette", InGameTab::Graphics, "Vignette", "Keep edge vignette post-effect.", SWITCH, EffectTiming::Start, Some("RAFX_VIGNETTE")),
    pic("aim_vignette", InGameTab::Graphics, "Aim & speed vignette", "Keep darkening vignette when aiming or driving fast.", SWITCH, EffectTiming::Start, Some("RAFX_AIM_VIGNETTE")),
    pic("dark_edges", InGameTab::Graphics, "Dark screen edges", "Keep top/bottom/edge local-exposure darkening gradient.", SWITCH, EffectTiming::Start, Some("RAFX_DARK_EDGES")),
    pic("heat_haze", InGameTab::Graphics, "Heat haze", "Keep thermal heat shimmer distortion.", SWITCH, EffectTiming::Start, Some("RAFX_HEAT_HAZE")),

    // --- Controller Sticks (in settings.ini) --------------------------------
    pic("left_stick_sensitivity", InGameTab::Controls, "Left stick sensitivity", "Scales gamepad left stick movement and steering response.", STICK_SCALES, EffectTiming::Now, None),
    pic("left_stick_curve", InGameTab::Controls, "Left stick curve", "Quadratic softens small stick deflections while keeping full push.", STICK_CURVES, EffectTiming::Now, None),
    pic("right_stick_sensitivity", InGameTab::Controls, "Right stick sensitivity", "Scales gamepad right stick camera turn rate.", STICK_SCALES, EffectTiming::Now, None),
    pic("right_stick_curve", InGameTab::Controls, "Right stick curve", "Quadratic softens fine right-stick camera aim.", STICK_CURVES, EffectTiming::Now, None),

    // --- Engine / Untested overrides ----------------------------------------
    eng("desired_fps", "Desired frame rate", "Target FPS hint stored in settings block.", &["30", "40", "60"], EffectTiming::Now),
    eng("directional_shadow_quality", "Sun shadow quality", "Quality of sun directional shadows.", QUALITY, EffectTiming::Reset),
    eng("global_illumination_quality", "Global illumination quality", "Quality of ray-traced / indirect global illumination.", QUALITY, EffectTiming::Reset),
    eng("graphics_quality_preset", "Graphics quality preset", "Internal engine preset index (0 to 3).", ZERO_TO_THREE, EffectTiming::Now),
    eng("lighting_quality", "Lighting quality", "Overall scene lighting quality.", QUALITY, EffectTiming::Now),
    eng("local_shadow_quality", "Local shadow quality", "Quality of local point/spot light shadows.", QUALITY, EffectTiming::Reset),
    eng("mirror_quality", "Mirror quality", "Quality of planar mirror reflections.", QUALITY, EffectTiming::Reset),
    eng("particle_quality", "Particle quality", "Quality of particle effects & sparks.", QUALITY, EffectTiming::Now),
    eng("reflection_quality", "Reflection quality", "Quality of reflections.", QUALITY, EffectTiming::Reset),
    eng("subsurface_scatter_quality", "Subsurface scattering", "Quality of skin and foliage subsurface scattering.", QUALITY, EffectTiming::Reset),
    eng("tessellation", "Tessellation", "Geometric tessellation quality.", QUALITY, EffectTiming::Now),
    eng("texture_quality", "Texture quality", "Engine texture quality index.", QUALITY, EffectTiming::Now),
    eng("volumetrics_quality", "Volumetrics quality", "Quality of volumetric fog and light shafts.", QUALITY, EffectTiming::Now),
    eng("water_quality", "Water quality", "Overall water shader & foam quality.", QUALITY, EffectTiming::Now),
    eng("async_compute_enabled", "Asynchronous compute", "Allow title async compute workloads.", SWITCH, EffectTiming::Now),
    eng("alpha_transmission", "Light through thin surfaces", "Quality of light transmission on foliage & cloth.", QUALITY, EffectTiming::Now),
    eng("bvh_quality", "Ray-tracing structure quality", "Quality of BVH ray-tracing acceleration structures.", QUALITY, EffectTiming::Now),
    eng("damage_models_enabled", "Damage models", "Enable deformation damage models on vehicles/props.", SWITCH, EffectTiming::Now),
    eng("decal_quality", "Decal quality", "Quality of tire marks, bullet holes & decals.", QUALITY, EffectTiming::Now),
    eng("decoration_resolution_shift", "Decoration texture shift", "Resolution shift on decoration textures (0 = full).", ZERO_TO_THREE, EffectTiming::Reset),
    eng("deepsurface_quality", "Deep surface quality", "Deformable mud/sand/snow surface quality.", QUALITY, EffectTiming::Reset),
    eng("directional_screen_space_shadow_quality", "Sun screen-space shadows", "Quality of contact shadows from sunlight.", ZERO_TO_THREE, EffectTiming::Now),
    eng("fur_display_quality", "Fur display quality", "Quality of fur rendering.", QUALITY, EffectTiming::Now),
    eng("grass_lod", "Grass detail distance", "Distance multiplier for grass density and fade.", SCALE_STD, EffectTiming::Now),
    eng("hair_gpu_memory_budget", "Hair memory budget", "GPU memory budget for strand hair.", QUALITY, EffectTiming::Now),
    eng("hair_simulation_quality", "Hair simulation quality", "Physics simulation quality for character hair.", QUALITY, EffectTiming::Now),
    eng("lod_scale", "Object detail distance", "Distance multiplier for high-detail meshes.", SCALE_STD, EffectTiming::Now),
    eng("tex_lod_scale_global", "Texture distance, all", "Global texture detail distance multiplier.", SCALE_STD, EffectTiming::Now),
    eng("tex_lod_scale_mat_high", "Texture distance, high mat.", "Texture distance scale for high-detail materials.", &["0.0625", "0.125", "0.1875", "0.25", "0.375", "0.5", "1"], EffectTiming::Now),
    eng("tex_lod_scale_mat_med", "Texture distance, medium mat.", "Texture distance scale for medium materials.", &["0.125", "0.25", "0.375", "0.5", "0.75", "1", "2"], EffectTiming::Now),
    eng("tex_lod_scale_mat_low", "Texture distance, low mat.", "Texture distance scale for low materials.", SCALE_STD, EffectTiming::Now),
    eng("tex_lod_scale_buildings", "Texture distance, buildings", "Building LOD distance multiplier.", SCALE_STD, EffectTiming::Now),
    eng("tex_lod_scale_objects", "Texture distance, objects", "Prop & object LOD distance multiplier.", SCALE_STD, EffectTiming::Now),
    eng("tex_lod_scale_hd", "Texture distance, HD models", "HD vehicle/character model distance scale.", SCALE_STD, EffectTiming::Now),
    eng("tex_lod_scale_orphan_hd", "Texture distance, lone HD", "Standalone HD model distance scale.", SCALE_STD, EffectTiming::Now),
    eng("tex_lod_scale_lod", "Texture distance, distant", "Distant LOD distance scale.", &["0.5", "1", "1.5", "2", "3", "4", "8"], EffectTiming::Now),
    eng("tex_lod_scale_slod1", "Texture distance, far 1", "Super-LOD tier 1 distance scale.", &["1", "2", "3", "4", "6", "8", "16"], EffectTiming::Now),
    eng("tex_lod_scale_slod2", "Texture distance, far 2", "Super-LOD tier 2 distance scale.", &["2", "4", "6", "8", "12", "16", "32"], EffectTiming::Now),
    eng("tex_lod_scale_slod3", "Texture distance, far 3", "Super-LOD tier 3 distance scale.", &["4", "8", "12", "16", "24", "32", "64"], EffectTiming::Now),
    eng("tex_lod_scale_slod4", "Texture distance, far 4", "Super-LOD tier 4 distance scale.", &["8", "16", "24", "32", "48", "64", "128"], EffectTiming::Now),
    eng("small_cull_threshold", "Small object cull size", "Screen size below which small props are culled.", &["0", "0.5", "1", "2", "4"], EffectTiming::Now),
    eng("max_tex_upgrades_per_frame", "Texture upgrades a frame", "Max streaming texture mip promotions per frame.", &["1", "2", "5", "10", "20", "40"], EffectTiming::Now),
    eng("texture_streaming_quality", "Texture streaming quality", "Streamer priority quality level.", QUALITY, EffectTiming::Now),
    eng("lens_flares_screen_res_div_exponent", "Lens flare resolution shift", "Screen divisor shift for lens flares (0 = full).", ZERO_TO_FOUR, EffectTiming::Now),
    eng("ped_max_texture_quality", "People texture limit", "Maximum texture tier for pedestrians/NPCs.", QUALITY, EffectTiming::Now),
    eng("ped_prop_max_texture_quality", "People props texture limit", "Maximum texture tier for pedestrian props.", QUALITY, EffectTiming::Now),
    eng("pom_quality", "Parallax occlusion quality", "Parallax occlusion mapping quality.", QUALITY, EffectTiming::Now),
    eng("rt_directional_shadows", "Ray-traced sun shadows", "Ray-traced sunlight shadow quality.", QUALITY, EffectTiming::Now),
    eng("rt_local_shadows", "Ray-traced local shadows", "Ray-traced local light shadow quality.", QUALITY, EffectTiming::Now),
    eng("rt_lod_light_shadows", "Ray-traced distant lights", "Ray-traced shadows on distant lights.", SWITCH, EffectTiming::Now),
    eng("rt_dynamic_shadows", "Ray-traced moving shadows", "Ray-traced shadows from dynamic objects.", SWITCH, EffectTiming::Now),
    eng("shadow_alpha_shadow_quality", "See-through shadow quality", "Alpha-tested foliage/fence shadow quality.", QUALITY, EffectTiming::Now),
    eng("shadow_alpha_tinted_shadows", "Tinted see-through shadows", "Colored shadows through stained glass/foliage.", SWITCH, EffectTiming::Now),
    eng("shadow_grass_shadows", "Grass shadows", "Shadow quality cast on and by grass.", QUALITY, EffectTiming::Now),
    eng("shadow_long_shadows", "Long shadows", "Extended sunset/sunrise shadow casting.", SWITCH, EffectTiming::Now),
    eng("shadow_particle_shadows", "Particle shadows", "Shadows cast by smoke/particle plumes.", SWITCH, EffectTiming::Now),
    eng("shadow_soft_shadows", "Soft shadows", "Shadow penumbra softness quality.", QUALITY, EffectTiming::Reset),
    eng("sharpen_intensity", "Sharpening strength (adv.)", "Secondary advanced graphics sharpening factor.", &["0", "0.25", "0.5", "0.75", "1", "1.25", "1.5", "2"], EffectTiming::Now),
    eng("ssro_sample_count", "Screen-space samples", "Samples per pixel for screen-space reflections/occlusion.", &["1", "2", "4", "8"], EffectTiming::Now),
    eng("transfer_queues_enabled", "Transfer queues", "Allow engine DMA copy/transfer queues.", SWITCH, EffectTiming::Now),
    eng("tree_quality", "Tree quality", "Foliage & tree mesh quality.", QUALITY, EffectTiming::Now),
    eng("tree_tessellation_enabled", "Tree tessellation", "Enable trunk/branch tessellation on trees.", SWITCH, EffectTiming::Now),
    eng("imposter_quality", "Imposter quality", "Quality of distant flat stand-in imposters.", QUALITY, EffectTiming::Now),
    eng("vehicle_lod_bias", "Vehicle detail bias", "Detail bias for nearby vehicles.", &["-1", "-0.5", "0", "0.5", "1"], EffectTiming::Now),
    eng("vehicle_max_texture_quality", "Vehicle texture limit", "Maximum texture tier for vehicles.", QUALITY, EffectTiming::Now),
    eng("vehicle_hd_count", "High-detail vehicles", "Max vehicles kept in HD geometry simultaneously.", &["0", "1", "2", "3", "4", "6", "8"], EffectTiming::Now),
    eng("volumetrics_lighting_quality", "Volumetric lighting quality", "Volumetric fog & scattering lighting quality.", QUALITY, EffectTiming::Reset),
    eng("volumetrics_raymarch_resolution_unclamped", "Volumetric full resolution", "Unclamped full-resolution volumetric raymarching.", SWITCH, EffectTiming::Reset),
    eng("water_lighting_quality", "Water lighting quality", "Caustics & subsurface water lighting quality.", QUALITY, EffectTiming::Reset),
    eng("water_reflection_res_x", "Water reflection width", "Water reflection RT width.", &["256", "512", "1024", "2048"], EffectTiming::Now),
    eng("water_reflection_res_y", "Water reflection height", "Water reflection RT height.", &["128", "256", "512", "1024"], EffectTiming::Now),
    eng("water_reflection_ssr", "Water screen-space reflection", "Enable SSR over water surfaces.", SWITCH, EffectTiming::Now),
    eng("water_simulation_quality", "Water simulation quality", "Physics wave simulation quality.", QUALITY, EffectTiming::Reset),
    eng("water_surface_wave_sim_quality", "Water wave simulation", "Surface ripple simulation quality.", QUALITY, EffectTiming::Now),
    eng("water_tessellation_quality", "Water tessellation", "Water geometry tessellation level.", QUALITY, EffectTiming::Now),
    eng("weapon_max_texture_quality", "Weapon texture limit", "Maximum texture tier for weapons.", QUALITY, EffectTiming::Now),
    eng("world_height_shadow_quality", "Height-map shadow quality", "Distant terrain heightmap shadow quality.", ZERO_TO_THREE, EffectTiming::Now),
    eng("map_msaa", "Map multisampling", "Anti-aliased pause map rendering.", SWITCH, EffectTiming::Now),
    eng("vrs_enabled", "Variable-rate shading", "Enable variable-rate shading where supported.", SWITCH, EffectTiming::Now),
    eng("timecycle_quality", "Time-of-day quality", "Atmosphere & timecycle interpolation quality.", QUALITY, EffectTiming::Now),
    eng("manual_mip_bias", "Texture level bias", "Engine mip bias (-2 sharper .. +1 blurrier).", &["-2", "-1", "-0.5", "0", "0.5", "1"], EffectTiming::Now),
];

#[derive(Debug, Clone)]
pub struct SettingsIni {
    pub path: PathBuf,
    pub lines: Vec<String>,
    pub values: HashMap<String, String>,
    pub dirty: bool,
    pub has_preset_backup: bool,
}

fn normalize_ini_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut sep = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            if sep && !out.is_empty() {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            sep = false;
        } else {
            sep = true;
        }
    }
    out
}

fn resolve_ini_key(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if let Some(m) = GAME_SETTINGS.iter().find(|m| m.key.eq_ignore_ascii_case(trimmed)) {
        return Some(m.key);
    }
    let norm = normalize_ini_key(trimmed);
    let aliased = match norm.as_str() {
        "texture_distance_all" | "texture_distance_global" => Some("tex_lod_scale_global"),
        "texture_distance_high_mat" | "texture_distance_mat_high" | "texture_distance_high_material" => {
            Some("tex_lod_scale_mat_high")
        }
        "texture_distance_medium_mat"
        | "texture_distance_med_mat"
        | "texture_distance_mat_med"
        | "texture_distance_medium_material" => Some("tex_lod_scale_mat_med"),
        "texture_distance_low_mat" | "texture_distance_mat_low" | "texture_distance_low_material" => {
            Some("tex_lod_scale_mat_low")
        }
        "texture_distance_buildings" => Some("tex_lod_scale_buildings"),
        "texture_distance_objects" => Some("tex_lod_scale_objects"),
        "texture_distance_hd_models" | "texture_distance_hd" => Some("tex_lod_scale_hd"),
        "texture_distance_lone_hd" | "texture_distance_orphan_hd" => Some("tex_lod_scale_orphan_hd"),
        "texture_distance_distant" | "texture_distance_lod" => Some("tex_lod_scale_lod"),
        "texture_distance_far_1" | "texture_distance_slod1" => Some("tex_lod_scale_slod1"),
        "texture_distance_far_2" | "texture_distance_slod2" => Some("tex_lod_scale_slod2"),
        "texture_distance_far_3" | "texture_distance_slod3" => Some("tex_lod_scale_slod3"),
        "texture_distance_far_4" | "texture_distance_slod4" => Some("tex_lod_scale_slod4"),
        "object_detail_distance" => Some("lod_scale"),
        "decoration_texture_shift" => Some("decoration_resolution_shift"),
        "texture_upgrades_a_frame" => Some("max_tex_upgrades_per_frame"),
        "texture_level_bias" => Some("manual_mip_bias"),
        "people_texture_limit" | "people_max_texture_quality" => Some("ped_max_texture_quality"),
        "people_props_texture_limit"
        | "people_prop_texture_limit"
        | "people_props_max_texture_quality" => Some("ped_prop_max_texture_quality"),
        "vehicle_texture_limit" => Some("vehicle_max_texture_quality"),
        "weapon_texture_limit" => Some("weapon_max_texture_quality"),
        _ => None,
    };
    if aliased.is_some() {
        return aliased;
    }
    GAME_SETTINGS
        .iter()
        .find(|m| normalize_ini_key(m.key) == norm || normalize_ini_key(m.label) == norm)
        .map(|m| m.key)
}

fn parse_ini_entry(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, val) = t.split_once('=')?;
    let val = val.split([';', '#']).next().unwrap_or("");
    Some((key.trim(), val.trim()))
}

impl SettingsIni {
    pub fn load(game_exe: Option<&Path>) -> Self {
        let path = settings::settings_ini_path(game_exe);
        Self::load_from_path(path)
    }

    pub fn load_from_path(path: PathBuf) -> Self {
        let text = fs::read_to_string(&path).unwrap_or_default();
        let has_preset_backup = path.with_extension("ini.pre-preset").is_file();
        Self::from_text(path, &text, has_preset_backup)
    }

    pub fn from_text(path: PathBuf, text: &str, has_preset_backup: bool) -> Self {
        let lines: Vec<String> = if text.is_empty() {
            Vec::new()
        } else {
            text.lines().map(str::to_owned).collect()
        };
        let mut values = HashMap::new();
        for line in &lines {
            if let Some((k, v)) = parse_ini_entry(line) {
                let canonical = resolve_ini_key(k).unwrap_or(k);
                values.insert(canonical.to_owned(), v.to_owned());
            }
        }
        Self {
            path,
            lines,
            values,
            dirty: false,
            has_preset_backup,
        }
    }

    pub fn get(&self, key: &str) -> &str {
        self.values
            .get(key)
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("default")
    }

    pub fn is_modified(&self, key: &str) -> bool {
        !self.get(key).eq_ignore_ascii_case("default")
    }

    pub fn set(&mut self, key: &str, value: &str, section: IniSection) {
        let val = value.trim();
        let formatted = format!("{key} = {val}");
        if let Some(pos) = self
            .lines
            .iter()
            .rposition(|l| parse_ini_entry(l).is_some_and(|(k, _)| k == key))
        {
            self.lines[pos] = formatted;
        } else {
            let header = format!("[{}]", section.header());
            if let Some(start) = self.lines.iter().position(|l| l.trim() == header) {
                let end = self.lines[start + 1..]
                    .iter()
                    .position(|l| l.trim().starts_with('['))
                    .map_or(self.lines.len(), |n| start + 1 + n);
                let after = (start + 1..end)
                    .rev()
                    .find(|&i| parse_ini_entry(&self.lines[i]).is_some())
                    .unwrap_or(start);
                self.lines.insert(after + 1, formatted);
            } else {
                if !self.lines.is_empty() && !self.lines.last().is_some_and(String::is_empty) {
                    self.lines.push(String::new());
                }
                self.lines.push(header);
                self.lines.push(formatted);
            }
        }
        self.values.insert(key.to_owned(), val.to_owned());
        self.dirty = true;
    }

    pub fn save(&mut self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Creating folder: {e}"))?;
        }
        let mut text = self.lines.join("\n");
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let tmp = self.path.with_extension("ini.new");
        fs::write(&tmp, text).map_err(|e| format!("Writing settings.ini: {e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("Saving settings.ini: {e}"))?;
        self.dirty = false;
        Ok(())
    }

    pub fn reset_tab(&mut self, tab: InGameTab) {
        for meta in GAME_SETTINGS.iter().filter(|m| m.tab == tab) {
            self.set(meta.key, "default", meta.section);
        }
    }

    pub fn reset_all_to_default(&mut self) {
        for meta in GAME_SETTINGS {
            self.set(meta.key, "default", meta.section);
        }
    }

    pub fn apply_preset_ps5_pro(&mut self) -> Result<(), String> {
        self.ensure_preset_backup()?;
        const PS5_PRO: &[(&str, &str)] = &[
            ("directional_shadow_quality", "ultra"),
            ("global_illumination_quality", "high"),
            ("lighting_quality", "ultra"),
            ("local_shadow_quality", "high"),
            ("mirror_quality", "high"),
            ("particle_quality", "high"),
            ("reflection_quality", "ultra"),
            ("subsurface_scatter_quality", "high"),
            ("tessellation", "high"),
            ("texture_quality", "ultra"),
            ("volumetrics_quality", "high"),
            ("water_quality", "ultra"),
            ("rt_directional_shadows", "high"),
            ("rt_local_shadows", "high"),
            ("rt_lod_light_shadows", "on"),
            ("rt_dynamic_shadows", "on"),
            ("shadow_soft_shadows", "high"),
            ("shadow_long_shadows", "on"),
            ("tree_quality", "high"),
            ("tree_tessellation_enabled", "on"),
            ("pom_quality", "high"),
            ("water_reflection_ssr", "on"),
            ("water_lighting_quality", "high"),
            ("water_simulation_quality", "high"),
        ];
        self.apply_preset_entries(PS5_PRO)
    }

    pub fn apply_preset_balanced(&mut self) -> Result<(), String> {
        const BALANCED: &[(&str, &str)] = &[
            ("directional_shadow_quality", "high"),
            ("global_illumination_quality", "medium"),
            ("lighting_quality", "high"),
            ("local_shadow_quality", "medium"),
            ("reflection_quality", "high"),
            ("volumetrics_quality", "medium"),
            ("water_quality", "high"),
            ("rt_directional_shadows", "medium"),
            ("rt_local_shadows", "medium"),
            ("shadow_soft_shadows", "medium"),
            ("draw_scale", "100%"),
        ];
        self.apply_preset_entries(BALANCED)
    }

    /// Applies an 8 GB VRAM-friendly Ray Tracing preset prioritizing stable frame times.
    pub fn apply_preset_rt_optimized(&mut self) -> Result<(), String> {
        const RT_OPTIMIZED: &[(&str, &str)] = &[
            ("bvh_quality", "medium"),
            ("rt_directional_shadows", "low"),
            ("rt_local_shadows", "low"),
            ("rt_lod_light_shadows", "on"),
            ("rt_dynamic_shadows", "on"),
            ("reflection_quality", "medium"),
            ("lighting_quality", "medium"),
            ("global_illumination_quality", "low"),
            ("shadow_soft_shadows", "medium"),
        ];
        self.apply_preset_entries(RT_OPTIMIZED)
    }

    fn apply_preset_entries(&mut self, entries: &[(&str, &str)]) -> Result<(), String> {
        self.ensure_preset_backup()?;
        for (k, v) in entries {
            let sec = GAME_SETTINGS
                .iter()
                .find(|m| m.key == *k)
                .map_or(IniSection::Untested, |m| m.section);
            self.set(k, v, sec);
        }
        self.save()
    }

    fn ensure_preset_backup(&mut self) -> Result<(), String> {
        let backup = self.path.with_extension("ini.pre-preset");
        if !backup.exists() {
            if let Some(parent) = backup.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Backup dir: {e}"))?;
            }
            if self.path.is_file() {
                fs::copy(&self.path, &backup).map_err(|e| format!("Backup settings.ini: {e}"))?;
            } else {
                fs::write(&backup, "").map_err(|e| format!("Backup settings.ini: {e}"))?;
            }
            self.has_preset_backup = true;
        }
        Ok(())
    }

    pub fn restore_preset_backup(&mut self) -> Result<(), String> {
        let backup = self.path.with_extension("ini.pre-preset");
        if !backup.is_file() {
            return Err("No pre-preset backup available.".to_owned());
        }
        let text = fs::read_to_string(&backup).map_err(|e| format!("Reading backup: {e}"))?;
        if text.trim().is_empty() && self.path.is_file() {
            let _ = fs::remove_file(&self.path);
        } else {
            fs::write(&self.path, &text).map_err(|e| format!("Restoring backup: {e}"))?;
        }
        let _ = fs::remove_file(&backup);
        *self = Self::load_from_path(self.path.clone());
        Ok(())
    }
}

/// Checks whether an external process environment variable locks this key in F10.
/// Launcher choices are synced cleanly via `settings.ini` and `bindings.ini` instead
/// of locking environment variables.
pub fn home_env_override_active(key: &str, _settings: &Settings) -> bool {
    let var = if key == "Prompts" {
        Some("RAFX_PROMPTS")
    } else {
        GAME_SETTINGS.iter().find(|m| m.key == key).and_then(|m| m.env_override)
    };
    var.is_some_and(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

#[derive(Debug, Clone)]
pub struct OverlayIni {
    pub path: PathBuf,
    pub corner: settings::PerfCorner,
    pub menu_scale: u32,
    pub overlay_opacity: u32,
    pub exists: bool,
}

impl OverlayIni {
    pub fn load(settings_ini_path: &Path, fallback: &Settings) -> Self {
        let path = settings_ini_path.with_file_name("overlay.ini");
        let mut out = Self {
            path: path.clone(),
            corner: fallback.perf_corner,
            menu_scale: fallback.menu_scale.clamp(75, 115),
            overlay_opacity: fallback.perf_opacity.clamp(40, 100),
            exists: false,
        };
        if let Ok(text) = fs::read_to_string(&path) {
            out.exists = true;
            for line in text.lines() {
                let Some((k, v)) = parse_binding_line(line) else { continue };
                match k {
                    "panel_position" => out.corner = settings::PerfCorner::parse(v),
                    "menu_scale" => {
                        if let Ok(n) = v.trim_end_matches('%').trim().parse::<u32>() {
                            out.menu_scale = n.clamp(75, 115);
                        }
                    }
                    "overlay_opacity" => {
                        if let Ok(n) = v.trim_end_matches('%').trim().parse::<u32>() {
                            out.overlay_opacity = n.clamp(40, 100);
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }

    pub fn save(&mut self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Creating overlay folder: {e}"))?;
        }
        let body = format!(
            "# Overlay preferences synchronized with Rafx Launcher & F10.\n\
             panel_position = {}\n\
             menu_scale = {}%\n\
             overlay_opacity = {}%\n",
            self.corner.ini_name(),
            self.menu_scale.clamp(75, 115),
            self.overlay_opacity.clamp(40, 100),
        );
        let tmp = self.path.with_extension("ini.new");
        fs::write(&tmp, body).map_err(|e| format!("Writing overlay.ini: {e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("Saving overlay.ini: {e}"))?;
        self.exists = true;
        Ok(())
    }
}

pub fn fps_cap_from_ini(v: &str) -> Option<settings::FpsCap> {
    match v.trim() {
        "default" => Some(settings::FpsCap::Title),
        "30" => Some(settings::FpsCap::Fps30),
        "40" => Some(settings::FpsCap::Fps40),
        "60" => Some(settings::FpsCap::Fps60),
        _ => None,
    }
}

pub fn fps_cap_to_ini(fps: settings::FpsCap) -> &'static str {
    fps.value().unwrap_or("default")
}

pub fn upscaler_from_ini(v: &str) -> Option<settings::Upscaler> {
    match v.trim().to_ascii_lowercase().as_str() {
        "default" => Some(settings::Upscaler::Title),
        "off" => Some(settings::Upscaler::Off),
        "dlss" => Some(settings::Upscaler::Dlss),
        "fsr" => Some(settings::Upscaler::Fsr),
        "xess" => Some(settings::Upscaler::Xess),
        _ => None,
    }
}

pub fn upscaler_to_ini(u: settings::Upscaler) -> &'static str {
    u.value().unwrap_or("default")
}

pub fn scale_from_ini(v: &str) -> Option<settings::UpscalerScale> {
    match v.trim().to_ascii_lowercase().as_str() {
        "default" => Some(settings::UpscalerScale::Auto),
        "native" => Some(settings::UpscalerScale::Native),
        "ultra quality" | "ultra_quality" => Some(settings::UpscalerScale::UltraQuality),
        "quality" => Some(settings::UpscalerScale::Quality),
        "balanced" => Some(settings::UpscalerScale::Balanced),
        "performance" => Some(settings::UpscalerScale::Performance),
        "ultra performance" | "ultra_performance" => Some(settings::UpscalerScale::Ultra),
        _ => None,
    }
}

pub fn scale_to_ini(s: settings::UpscalerScale) -> &'static str {
    s.value().unwrap_or("default")
}

pub fn input_from_prompts(prompts: &str, current: InputKind) -> InputKind {
    match prompts.trim().to_ascii_lowercase().as_str() {
        "keys" => InputKind::Keyboard,
        "xbox" => InputKind::Controller,
        "playstation" => InputKind::PlayStation,
        "auto" => InputKind::Auto,
        _ => current,
    }
}

/// Pushes Launcher (`Home` + `Settings`) choices into `settings.ini`, `bindings.ini`, and `overlay.ini`.
pub fn sync_launcher_to_inis(
    settings: &Settings,
    ini: &mut SettingsIni,
    bindings: &mut BindingsIni,
    overlay: &mut OverlayIni,
) {
    let fps_val = fps_cap_to_ini(settings.start.fps);
    if !(settings.start.fps == settings::FpsCap::Title && ini.get("frame_rate") == "20")
        && !ini.get("frame_rate").eq_ignore_ascii_case(fps_val)
    {
        ini.set("frame_rate", fps_val, IniSection::Picture);
    }
    let up_val = upscaler_to_ini(settings.start.upscaler);
    if !ini.get("upscaler").eq_ignore_ascii_case(up_val) {
        ini.set("upscaler", up_val, IniSection::Picture);
    }
    let sc_val = scale_to_ini(settings.start.scale);
    if !ini.get("upscaler_mode").eq_ignore_ascii_case(sc_val) {
        ini.set("upscaler_mode", sc_val, IniSection::Picture);
    }
    if [50, 75, 100, 125, 150, 175].contains(&settings.perf_scale) {
        let ps = format!("{}%", settings.perf_scale);
        if ini.get("panel_scale") != ps {
            ini.set("panel_scale", &ps, IniSection::Picture);
        }
    }
    let prompts = settings.input.prompts();
    if !bindings.get_str("Prompts", "auto").eq_ignore_ascii_case(prompts) {
        bindings.set("Prompts", prompts);
    }
    overlay.corner = settings.perf_corner;
    overlay.menu_scale = settings.menu_scale.clamp(75, 115);
    overlay.overlay_opacity = settings.perf_opacity.clamp(40, 100);
}

/// Pulls `.ini` / `F10` state back into Launcher (`Home` + `Settings`). Returns true if `Settings` changed.
pub fn sync_inis_to_launcher(
    ini: &SettingsIni,
    bindings: &BindingsIni,
    overlay: &OverlayIni,
    settings: &mut Settings,
) -> bool {
    let mut changed = false;
    if let Some(fps) = fps_cap_from_ini(ini.get("frame_rate"))
        && settings.start.fps != fps
    {
        settings.start.fps = fps;
        changed = true;
    }
    if let Some(up) = upscaler_from_ini(ini.get("upscaler"))
        && settings.start.upscaler != up
    {
        settings.start.upscaler = up;
        changed = true;
    }
    if let Some(sc) = scale_from_ini(ini.get("upscaler_mode"))
        && settings.start.scale != sc
    {
        settings.start.scale = sc;
        changed = true;
    }
    if let Ok(ps) = ini.get("panel_scale").trim_end_matches('%').trim().parse::<u32>()
        && (50..=175).contains(&ps)
        && settings.perf_scale != ps
    {
        settings.perf_scale = ps;
        changed = true;
    }
    let inp = input_from_prompts(bindings.get_str("Prompts", "auto"), settings.input);
    if settings.input != inp {
        settings.input = inp;
        changed = true;
    }
    if overlay.exists {
        if settings.perf_corner != overlay.corner {
            settings.perf_corner = overlay.corner;
            changed = true;
        }
        if settings.menu_scale != overlay.menu_scale {
            settings.menu_scale = overlay.menu_scale;
            changed = true;
        }
        if settings.perf_opacity != overlay.overlay_opacity {
            settings.perf_opacity = overlay.overlay_opacity;
            changed = true;
        }
    }
    changed
}

// --- Canonical `bindings.ini` model -----------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct ControlBindMeta {
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    pub default_text: &'static str,
}

/// Exact match with `crates/rafx-hle/src/modules/gameinput/mnk.rs::CONTROLS`.
pub const KEYBIND_CONTROLS: &[ControlBindMeta] = &[
    ControlBindMeta { key: "MoveUp", label: "Move / Gas (LS Up)", about: "Move forward on foot, accelerate in vehicles when KeyboardDriving=1.", default_text: "W" },
    ControlBindMeta { key: "MoveDown", label: "Back / Brake (LS Down)", about: "Move backward on foot, brake/reverse in vehicles when KeyboardDriving=1.", default_text: "S" },
    ControlBindMeta { key: "MoveLeft", label: "Strafe / Steer Left", about: "Left stick left.", default_text: "A" },
    ControlBindMeta { key: "MoveRight", label: "Strafe / Steer Right", about: "Left stick right.", default_text: "D" },
    ControlBindMeta { key: "Sprint", label: "Auto-Sprint (Optional)", about: "Optional dedicated sprint key while moving.", default_text: "none" },
    ControlBindMeta { key: "RT", label: "Shoot / Right Trigger", about: "Right trigger (shoot on foot, throttle up in aircraft).", default_text: "Mouse1" },
    ControlBindMeta { key: "LT", label: "Aim / Left Trigger", about: "Left trigger (aim on foot, throttle down in aircraft).", default_text: "Mouse2" },
    ControlBindMeta { key: "A", label: "Sprint / Confirm (A)", about: "Xbox A button: sprint/run, confirm in menus.", default_text: "Shift, Enter" },
    ControlBindMeta { key: "B", label: "Reload / Cancel (B)", about: "Xbox B button: reload, cancel/back.", default_text: "R, Backspace" },
    ControlBindMeta { key: "X", label: "Jump / Melee (X)", about: "Xbox X button: jump, climb, weapon switch.", default_text: "Space, X" },
    ControlBindMeta { key: "Y", label: "Enter / Exit Vehicle (Y)", about: "Xbox Y button.", default_text: "F" },
    ControlBindMeta { key: "LB", label: "Weapon Wheel (LB)", about: "Xbox Left Bumper.", default_text: "Tab" },
    ControlBindMeta { key: "RB", label: "Cover / Car Fire (RB)", about: "Xbox Right Bumper.", default_text: "Q, Mouse5" },
    ControlBindMeta { key: "LS", label: "Crouch / Horn (LS)", about: "Left Stick click (crouch on foot, horn in car).", default_text: "Ctrl" },
    ControlBindMeta { key: "RS", label: "Look Behind (RS)", about: "Right Stick click.", default_text: "C, Mouse3" },
    ControlBindMeta { key: "Focus", label: "Focus / Special (LS+RS)", about: "Simultaneous LS + RS press.", default_text: "CapsLock, Mouse4" },
    ControlBindMeta { key: "Menu", label: "Pause / Menu (Start)", about: "Open pause menu.", default_text: "Esc" },
    ControlBindMeta { key: "View", label: "Camera / Map (View)", about: "Cycle camera distance or aircraft map.", default_text: "V" },
    ControlBindMeta { key: "DpadUp", label: "D-Pad Up (Phone)", about: "Cellphone.", default_text: "Up" },
    ControlBindMeta { key: "DpadDown", label: "D-Pad Down", about: "Quick navigation.", default_text: "Down" },
    ControlBindMeta { key: "DpadLeft", label: "D-Pad Left", about: "Vehicle menu.", default_text: "Left" },
    ControlBindMeta { key: "DpadRight", label: "D-Pad Right / Interact", about: "Context interact / Partner menu.", default_text: "E, Right" },
    ControlBindMeta { key: "Handbrake", label: "Driving Handbrake (A)", about: "Land-vehicle handbrake when KeyboardDriving=1.", default_text: "Space" },
    ControlBindMeta { key: "AircraftYawLeft", label: "Aircraft Yaw Left (X)", about: "Yaw left in aircraft.", default_text: "Q" },
    ControlBindMeta { key: "AircraftYawRight", label: "Aircraft Yaw Right (B)", about: "Yaw right in aircraft.", default_text: "E" },
    ControlBindMeta { key: "Headlights", label: "Vehicle Headlights (Native)", about: "Native PC headlights toggle (NativeActions=1).", default_text: "H" },
    ControlBindMeta { key: "QuickThrow", label: "Quick Throw / Detonate", about: "Native PC quick-throw while aiming (NativeActions=1).", default_text: "G" },
    ControlBindMeta { key: "SwitchShoulder", label: "Switch Shoulder (Aiming)", about: "Native PC shoulder swap while aiming (NativeActions=1).", default_text: "X" },
    ControlBindMeta { key: "Dive", label: "Swim Dive (Native)", about: "Native PC underwater dive while swimming (NativeActions=1).", default_text: "Ctrl" },
    ControlBindMeta { key: "VehicleAim", label: "Vehicle Drive-By Aim", about: "Native PC car/boat drive-by aim (NativeActions=1).", default_text: "Mouse2" },
    ControlBindMeta { key: "RightStickMouse", label: "Mouse -> Right Stick", about: "Hold to steer Right Stick directly (hotwire/lockpick).", default_text: "Alt" },
    ControlBindMeta { key: "LookUp", label: "Right Stick Up (Minigame)", about: "Keyboard Right Stick up.", default_text: "I" },
    ControlBindMeta { key: "LookDown", label: "Right Stick Down (Minigame)", about: "Keyboard Right Stick down.", default_text: "K" },
    ControlBindMeta { key: "LookLeft", label: "Right Stick Left (Minigame)", about: "Keyboard Right Stick left.", default_text: "J" },
    ControlBindMeta { key: "LookRight", label: "Right Stick Right (Minigame)", about: "Keyboard Right Stick right.", default_text: "L" },
];

pub const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0032, 0.0040, 0.0050,
    0.0065, 0.0080,
];
pub const STICK_SENS_STEPS: &[f32] = &[
    0.045, 0.060, 0.075, 0.090, 0.100, 0.120, 0.135, 0.150, 0.175, 0.220, 0.260, 0.300, 0.350,
    0.420, 0.500, 0.620, 0.780, 1.000,
];

#[derive(Debug, Clone)]
pub struct BindingsIni {
    pub path: PathBuf,
    pub lines: Vec<String>,
    pub entries: HashMap<String, String>,
    pub dirty: bool,
}

fn parse_binding_line(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim(), v.trim()))
}

fn parse_bool(val: Option<&str>, default: bool) -> bool {
    match val.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "on" | "true" | "yes") => true,
        Some("0" | "off" | "false" | "no") => false,
        _ => default,
    }
}

impl BindingsIni {
    pub fn load() -> Self {
        Self::load_from_path(settings::bindings_ini_path())
    }

    pub fn load_from_path(path: PathBuf) -> Self {
        let text = fs::read_to_string(&path).unwrap_or_else(|_| Self::default_text().to_owned());
        Self::from_text(path, &text)
    }

    pub fn from_text(path: PathBuf, text: &str) -> Self {
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let mut entries = HashMap::new();
        for l in &lines {
            if let Some((k, v)) = parse_binding_line(l) {
                entries.insert(k.to_ascii_lowercase(), v.to_owned());
            }
        }
        Self {
            path,
            lines,
            entries,
            dirty: false,
        }
    }

    pub const fn default_text() -> &'static str {
        "\
# Edit while the game is closed, or live via F10 -> Controls.
# Live hotkeys: F5 = on-foot mode, F6 = cursor lock, F8 = auto-center, [/] = AimSensitivity
Sensitivity = 0.135
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
MenuMouse = 1
Prompts = auto
KeyboardDriving = 1
VehicleAutoCenter = auto
NativeActions = 1
WheelWeaponSwitch = 1
Headlights = H
QuickThrow = G
SwitchShoulder = X
Dive = Ctrl
VehicleAim = Mouse2
Handbrake = Space
AircraftYawLeft = Q
AircraftYawRight = E
Focus = CapsLock, Mouse4
RightStickMouse = Alt
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
Sprint = none
SprintMode = tap
RT = Mouse1
LT = Mouse2
A = Shift, Enter
B = R, Backspace
X = Space, X
Y = F
LB = Tab
RB = Q, Mouse5
LS = Ctrl
RS = C, Mouse3
Menu = Esc
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = E, Right
LookUp = I
LookDown = K
LookLeft = J
LookRight = L
"
    }

    pub fn get_str<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.entries
            .get(&key.to_ascii_lowercase())
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(default)
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        parse_bool(self.entries.get(&key.to_ascii_lowercase()).map(String::as_str), default)
    }

    pub fn get_f32(&self, key: &str, default: f32) -> f32 {
        self.entries
            .get(&key.to_ascii_lowercase())
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(default)
    }

    pub fn set(&mut self, key: &str, val: &str) {
        let lower = key.to_ascii_lowercase();
        let line = format!("{key} = {val}");
        if let Some(pos) = self
            .lines
            .iter()
            .rposition(|l| parse_binding_line(l).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)))
        {
            self.lines[pos] = line;
        } else {
            self.lines.push(line);
        }
        self.entries.insert(lower, val.to_owned());
        self.dirty = true;
    }

    pub fn set_bool(&mut self, key: &str, on: bool) {
        self.set(key, if on { "1" } else { "0" });
    }

    pub fn save(&mut self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Creating bindings folder: {e}"))?;
        }
        let mut text = self.lines.join("\n");
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let tmp = self.path.with_extension("ini.new");
        fs::write(&tmp, text).map_err(|e| format!("Writing bindings.ini: {e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("Saving bindings.ini: {e}"))?;
        self.dirty = false;
        Ok(())
    }

    pub fn reset_defaults(&mut self) -> Result<(), String> {
        let path = self.path.clone();
        *self = Self::from_text(path, Self::default_text());
        self.save()
    }
}

/// Converts an `egui::Key` (or pointer button) into the canonical token read by `mnk.rs::key()`.
pub fn egui_key_to_mnk_token(key: eframe::egui::Key) -> Option<&'static str> {
    use eframe::egui::Key;
    Some(match key {
        Key::A => "A", Key::B => "B", Key::C => "C", Key::D => "D", Key::E => "E",
        Key::F => "F", Key::G => "G", Key::H => "H", Key::I => "I", Key::J => "J",
        Key::K => "K", Key::L => "L", Key::M => "M", Key::N => "N", Key::O => "O",
        Key::P => "P", Key::Q => "Q", Key::R => "R", Key::S => "S", Key::T => "T",
        Key::U => "U", Key::V => "V", Key::W => "W", Key::X => "X", Key::Y => "Y",
        Key::Z => "Z",
        Key::Num0 => "0", Key::Num1 => "1", Key::Num2 => "2", Key::Num3 => "3", Key::Num4 => "4",
        Key::Num5 => "5", Key::Num6 => "6", Key::Num7 => "7", Key::Num8 => "8", Key::Num9 => "9",
        Key::Tab => "Tab",
        Key::Enter => "Enter",
        Key::Backspace => "Backspace",
        Key::Space => "Space",
        Key::Insert => "Insert",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::End => "End",
        Key::Home => "Home",
        Key::ArrowLeft => "Left",
        Key::ArrowUp => "Up",
        Key::ArrowRight => "Right",
        Key::ArrowDown => "Down",
        Key::F1 => "F1", Key::F2 => "F2", Key::F3 => "F3", Key::F4 => "F4",
        Key::F5 => "F5", Key::F6 => "F6", Key::F7 => "F7", Key::F8 => "F8",
        Key::F9 => "F9", Key::F11 => "F11", Key::F12 => "F12",
        Key::Comma => "Comma",
        Key::Minus => "Minus",
        Key::Period => "Period",
        Key::Slash => "Slash",
        Key::Backtick => "Grave",
        Key::OpenBracket => "LBracket",
        Key::Backslash => "Backslash",
        Key::CloseBracket => "RBracket",
        Key::Quote => "Quote",
        Key::Semicolon => "Semicolon",
        Key::Equals => "Equals",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_ini_roundtrips_and_preserves_comments() {
        let dir = std::env::temp_dir().join(format!("rafx-ingame-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("settings.ini");
        let initial = "; header comment\n[picture]\n; keep this comment\nupscaler = dlss\n\n[untested]\nwater_quality = high\n";
        let mut ini = SettingsIni::from_text(path.clone(), initial, false);
        assert_eq!(ini.get("upscaler"), "dlss");
        assert_eq!(ini.get("water_quality"), "high");
        assert_eq!(ini.get("hdr"), "default");

        ini.set("hdr", "on", IniSection::Picture);
        ini.set("water_quality", "ultra", IniSection::Untested);
        ini.save().unwrap();

        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("; header comment"));
        assert!(saved.contains("; keep this comment"));
        assert!(saved.contains("hdr = on"));
        assert!(saved.contains("water_quality = ultra"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launcher_settings_and_overlay_inis_sync_bidirectionally() {
        let dir = std::env::temp_dir().join(format!("rafx-sync-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ini_path = dir.join("settings.ini");
        let bind_path = dir.join("bindings.ini");

        let mut settings = Settings::default();
        settings.start.fps = settings::FpsCap::Fps60;
        settings.start.upscaler = settings::Upscaler::Xess;
        settings.start.scale = settings::UpscalerScale::Quality;
        settings.perf_scale = 125;
        settings.perf_corner = settings::PerfCorner::BottomRight;
        settings.menu_scale = 90;
        settings.perf_opacity = 75;
        settings.input = InputKind::PlayStation;

        let mut ini = SettingsIni::from_text(ini_path.clone(), "", false);
        let mut bindings = BindingsIni::from_text(bind_path, BindingsIni::default_text());
        let mut overlay = OverlayIni::load(&ini_path, &settings);

        sync_launcher_to_inis(&settings, &mut ini, &mut bindings, &mut overlay);
        overlay.save().unwrap();
        assert_eq!(ini.get("frame_rate"), "60");
        assert_eq!(ini.get("upscaler"), "xess");
        assert_eq!(ini.get("upscaler_mode"), "quality");
        assert_eq!(ini.get("panel_scale"), "125%");
        assert_eq!(bindings.get_str("Prompts", ""), "playstation");

        // Simulate F10 changing values back on disk and syncing back to Launcher.
        ini.set("frame_rate", "40", IniSection::Picture);
        ini.set("upscaler", "dlss", IniSection::Picture);
        ini.set("upscaler_mode", "native", IniSection::Picture);
        ini.set("panel_scale", "150%", IniSection::Picture);
        bindings.set("Prompts", "xbox");
        fs::write(
            ini_path.with_file_name("overlay.ini"),
            "panel_position = top-right\nmenu_scale = 110%\noverlay_opacity = 65%\n",
        )
        .unwrap();

        let reloaded_overlay = OverlayIni::load(&ini_path, &Settings::default());
        assert!(sync_inis_to_launcher(&ini, &bindings, &reloaded_overlay, &mut settings));
        assert_eq!(settings.start.fps, settings::FpsCap::Fps40);
        assert_eq!(settings.start.upscaler, settings::Upscaler::Dlss);
        assert_eq!(settings.start.scale, settings::UpscalerScale::Native);
        assert_eq!(settings.perf_scale, 150);
        assert_eq!(settings.perf_corner, settings::PerfCorner::TopRight);
        assert_eq!(settings.menu_scale, 110);
        assert_eq!(settings.perf_opacity, 65);
        assert_eq!(settings.input, InputKind::Controller);
        assert!(!home_env_override_active("upscaler_mode", &settings));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bindings_ini_preserves_comments_and_edits() {
        let mut ini = BindingsIni::from_text(PathBuf::from("bindings.ini"), BindingsIni::default_text());
        assert!(ini.get_bool("NativeAim", false));
        assert_eq!(ini.get_str("MoveUp", ""), "W");
        ini.set("MoveUp", "I");
        ini.set_bool("InvertY", true);
        let text = ini.lines.join("\n");
        assert!(text.contains("# Live hotkeys:"));
        assert!(text.contains("MoveUp = I"));
        assert!(text.contains("InvertY = 1"));
    }

    #[test]
    fn rt_8gb_preset_sets_expected_rt_and_lighting_keys() {
        let dir = std::env::temp_dir().join(format!("rafx-rt8gb-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        let mut ini = SettingsIni::from_text(path, "", false);

        ini.apply_preset_rt_optimized().unwrap();
        assert_eq!(ini.get("bvh_quality"), "medium");
        assert_eq!(ini.get("rt_directional_shadows"), "low");
        assert_eq!(ini.get("rt_local_shadows"), "low");
        assert_eq!(ini.get("rt_lod_light_shadows"), "on");
        assert_eq!(ini.get("rt_dynamic_shadows"), "on");
        assert_eq!(ini.get("reflection_quality"), "medium");
        assert_eq!(ini.get("lighting_quality"), "medium");
        assert_eq!(ini.get("global_illumination_quality"), "low");
        assert_eq!(ini.get("shadow_soft_shadows"), "medium");
        assert!(ini.has_preset_backup);

        let _ = fs::remove_dir_all(&dir);
    }
}
