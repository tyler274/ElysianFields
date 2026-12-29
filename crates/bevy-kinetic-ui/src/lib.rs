#![forbid(unsafe_code)]
//! Standalone, upstreamable Bevy `0.20.1` kinetic menu choreography crate.
//!
//! Provides:
//! - Three clean-room style presets (`PunkCutout`, `PainterlySerif`, `StickerOrbit`)
//! - Analytical harmonic spring solver (`SpringScalar`, `SpringVec3`) + easing curves
//! - State-dependent `(FromTab, ToTab)` 3D camera choreography with `ReducedMotion` snap
//! - Audio-visual coupling messages (`UiSfxEvent`)
//! - Three `naga 30.0.2`-validated WESL `UiMaterial` shaders (`WGSL`, `SPIR-V`, `MSL`)

pub mod camera;
pub mod events;
pub mod spring;
pub mod spring_and_stagger_bounds;
pub mod theme;
pub mod uniforms;

use std::collections::BTreeMap;

use bevy::app::{App, Plugin, Update};
use bevy::asset::Assets;
use bevy::ecs::resource::Resource;
use bevy::shader::Shader;
use ef_shader_lab::{
    ShaderValidationReport, WeslCompileOptions, WeslError, WeslFeatureFlags, compile_wesl_source,
    validate_and_reflect_wgsl, verify_wesl_syntax_hygiene,
};
use serde::{Deserialize, Serialize};

pub use camera::{
    CameraChoreographer, CameraShot, MenuPoseTransitionTable, MenuTabId, PoseTransitionSpec,
    TransitionCurveKind, advance_camera_choreography,
};
pub use events::{UiSfxEvent, UiSfxKind};
pub use spring::{
    SpringParams, SpringScalar, SpringVec3, cubic_bezier_eval, damping_ratio_from_overshoot,
    exp_ease_out, overshoot_ratio, settle_time_ms, shortest_angle_delta_deg,
};
pub use spring_and_stagger_bounds::{
    CRITICALLY_DAMPED_BPS, DEFAULT_STAGGER_MS, KineticBoundError, MAX_DAMPING_RATIO_BPS,
    MAX_SEQUENCE_MS, MAX_STAGGER_MS, MIN_DAMPING_RATIO_BPS, MIN_STAGGER_MS, SpringDampingRegime,
    checked_stagger_offset_ms_pure, clamp_damping_ratio_bps_pure, clamp_stagger_delay_ms_pure,
    clamped_stagger_offset_ms_pure, classify_damping_regime_pure, validate_damping_ratio_bps_pure,
    validate_stagger_delay_ms_pure,
};
pub use theme::{
    KineticPalette, KineticThemePreset, KineticThemeStyle, MotionMode, ThemeValidationError,
};
pub use uniforms::{
    HALFTONE_BACKDROP_SHADER_ASSET_PATH, HALFTONE_BACKDROP_UNIFORM_BYTES, HalftoneBackdropUniforms,
    HalftoneGhostBackdropMaterial, KineticWipeTransitionMaterial, KineticWipeUniforms,
    REDUCED_MOTION_SPEED_SCALE, SKEWED_PANEL_SHADER_ASSET_PATH, SKEWED_PANEL_UNIFORM_BYTES,
    SkewedPanelUniforms, SkewedTrapezoidPanelMaterial, WIPE_TRANSITION_SHADER_ASSET_PATH,
    WIPE_TRANSITION_UNIFORM_BYTES, evaluate_halftone_drift, evaluate_skewed_uv,
    evaluate_wipe_progress,
};

/// Embedded native Bevy `0.20.1` WESL source for skewed trapezoid/brush panels.
pub const WESL_SKEWED_TRAPEZOID_PANEL: &str =
    include_str!("../assets/shaders/skewed_trapezoid_panel.wesl");

/// Embedded native Bevy `0.20.1` WESL source for diagonal shard/brush transition wipes.
pub const WESL_KINETIC_WIPE_TRANSITION: &str =
    include_str!("../assets/shaders/kinetic_wipe_transition.wesl");

/// Embedded native Bevy `0.20.1` WESL source for halftone/starburst ghost backdrops.
pub const WESL_HALFTONE_GHOST_BACKDROP: &str =
    include_str!("../assets/shaders/halftone_ghost_backdrop.wesl");

/// Canonical module path for `skewed_trapezoid_panel.wesl`.
pub const SKEWED_PANEL_MODULE_PATH: &str = "package::skewed_trapezoid_panel";

/// Canonical module path for `kinetic_wipe_transition.wesl`.
pub const WIPE_TRANSITION_MODULE_PATH: &str = "package::kinetic_wipe_transition";

/// Canonical module path for `halftone_ghost_backdrop.wesl`.
pub const HALFTONE_BACKDROP_MODULE_PATH: &str = "package::halftone_ghost_backdrop";

/// Compile-time `@if(...)` flags for `skewed_trapezoid_panel.wesl` (`4` permutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct SkewedPanelFlags {
    /// Enables ragged brushstroke edge perturbation (`BRUSH_EDGE`).
    pub brush_edge: bool,
    /// Suppresses shimmer motion for accessibility (`REDUCED_MOTION`).
    pub reduced_motion: bool,
}

impl SkewedPanelFlags {
    /// Exhaustive list of all `4` feature permutations.
    #[must_use]
    pub const fn all_permutations() -> [Self; 4] {
        [
            Self {
                brush_edge: false,
                reduced_motion: false,
            },
            Self {
                brush_edge: true,
                reduced_motion: false,
            },
            Self {
                brush_edge: false,
                reduced_motion: true,
            },
            Self {
                brush_edge: true,
                reduced_motion: true,
            },
        ]
    }

    /// Deterministic compact permutation label.
    #[must_use]
    pub fn label(self) -> String {
        format!(
            "brush={}_reduced={}",
            u8::from(self.brush_edge),
            u8::from(self.reduced_motion),
        )
    }
}

/// Compile-time `@if(...)` flags for `kinetic_wipe_transition.wesl` (`4` permutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct WipeTransitionFlags {
    /// Enables jagged brushstroke shard edge (`BRUSH_SHARD`).
    pub brush_shard: bool,
    /// Collapses sweep travel into a clean cut/fade (`REDUCED_MOTION`).
    pub reduced_motion: bool,
}

impl WipeTransitionFlags {
    /// Exhaustive list of all `4` feature permutations.
    #[must_use]
    pub const fn all_permutations() -> [Self; 4] {
        [
            Self {
                brush_shard: false,
                reduced_motion: false,
            },
            Self {
                brush_shard: true,
                reduced_motion: false,
            },
            Self {
                brush_shard: false,
                reduced_motion: true,
            },
            Self {
                brush_shard: true,
                reduced_motion: true,
            },
        ]
    }

    /// Deterministic compact permutation label.
    #[must_use]
    pub fn label(self) -> String {
        format!(
            "shard={}_reduced={}",
            u8::from(self.brush_shard),
            u8::from(self.reduced_motion),
        )
    }
}

/// Compile-time `@if(...)` flags for `halftone_ghost_backdrop.wesl` (`4` permutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct HalftoneBackdropFlags {
    /// Enables radial comic starburst grid accent (`STARBURST_GRID`).
    pub starburst_grid: bool,
    /// Clamps scroll drift speed (`REDUCED_MOTION`).
    pub reduced_motion: bool,
}

impl HalftoneBackdropFlags {
    /// Exhaustive list of all `4` feature permutations.
    #[must_use]
    pub const fn all_permutations() -> [Self; 4] {
        [
            Self {
                starburst_grid: false,
                reduced_motion: false,
            },
            Self {
                starburst_grid: true,
                reduced_motion: false,
            },
            Self {
                starburst_grid: false,
                reduced_motion: true,
            },
            Self {
                starburst_grid: true,
                reduced_motion: true,
            },
        ]
    }

    /// Deterministic compact permutation label.
    #[must_use]
    pub fn label(self) -> String {
        format!(
            "starburst={}_reduced={}",
            u8::from(self.starburst_grid),
            u8::from(self.reduced_motion),
        )
    }
}

/// Compiled and `naga 30.0.2`-validated WESL shader output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledKineticShader {
    /// Logical module path.
    pub module_path: String,
    /// Feature permutation label.
    pub feature_label: String,
    /// Resolved dependency module paths in topological order.
    pub resolved_modules: Vec<String>,
    /// Final pure WGSL source emitted before `naga` validation.
    pub wgsl_source: String,
    /// Strict `naga 30.0.2` validation report (WGSL, SPIR-V, MSL).
    pub report: ShaderValidationReport,
}

/// Consolidated validation summary spanning all 12 permutations (3 shaders * 4 flags).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KineticShaderSuiteReport {
    /// Validated `skewed_trapezoid_panel.wesl` permutations (expected `4`).
    pub panel_permutations: usize,
    /// Validated `kinetic_wipe_transition.wesl` permutations (expected `4`).
    pub wipe_permutations: usize,
    /// Validated `halftone_ghost_backdrop.wesl` permutations (expected `4`).
    pub backdrop_permutations: usize,
    /// Total permutations validated (expected `12`).
    pub total_permutations: usize,
    /// `true` when all syntax hygiene checks and backend compiles passed.
    pub all_valid: bool,
    /// Per-permutation `naga 30.0.2` validation reports.
    pub reports: Vec<ShaderValidationReport>,
}

fn compile_shader_with_flags(
    module_path: &str,
    source: &str,
    extra_flag_name: &str,
    extra_flag_value: bool,
    reduced_motion: bool,
    feature_label: String,
) -> Result<CompiledKineticShader, WeslError> {
    verify_wesl_syntax_hygiene(module_path, source)?;
    let mut extra_flags = BTreeMap::new();
    let _prev = extra_flags.insert(extra_flag_name.to_owned(), extra_flag_value);
    let options = WeslCompileOptions {
        features: WeslFeatureFlags {
            solari_live: false,
            hosiery_aniso: false,
            reduced_motion,
        },
        extra_flags,
        constants: WeslCompileOptions::default_constants(),
    };
    let (wgsl_source, resolved_modules) =
        compile_wesl_source(module_path, source, &BTreeMap::new(), &options)?;
    let label = format!("{module_path}[{feature_label}]");
    let report = validate_and_reflect_wgsl(&label, &wgsl_source)?;
    Ok(CompiledKineticShader {
        module_path: module_path.to_owned(),
        feature_label,
        resolved_modules,
        wgsl_source,
        report,
    })
}

/// Compile and strictly validate `skewed_trapezoid_panel.wesl`.
pub fn compile_skewed_panel_wesl(
    flags: SkewedPanelFlags,
) -> Result<CompiledKineticShader, WeslError> {
    compile_shader_with_flags(
        SKEWED_PANEL_MODULE_PATH,
        WESL_SKEWED_TRAPEZOID_PANEL,
        "BRUSH_EDGE",
        flags.brush_edge,
        flags.reduced_motion,
        flags.label(),
    )
}

/// Compile and strictly validate `kinetic_wipe_transition.wesl`.
pub fn compile_wipe_transition_wesl(
    flags: WipeTransitionFlags,
) -> Result<CompiledKineticShader, WeslError> {
    compile_shader_with_flags(
        WIPE_TRANSITION_MODULE_PATH,
        WESL_KINETIC_WIPE_TRANSITION,
        "BRUSH_SHARD",
        flags.brush_shard,
        flags.reduced_motion,
        flags.label(),
    )
}

/// Compile and strictly validate `halftone_ghost_backdrop.wesl`.
pub fn compile_halftone_backdrop_wesl(
    flags: HalftoneBackdropFlags,
) -> Result<CompiledKineticShader, WeslError> {
    compile_shader_with_flags(
        HALFTONE_BACKDROP_MODULE_PATH,
        WESL_HALFTONE_GHOST_BACKDROP,
        "STARBURST_GRID",
        flags.starburst_grid,
        flags.reduced_motion,
        flags.label(),
    )
}

/// Validate all 12 `@if(...)` permutations across all three WESL shaders via `naga 30.0.2`.
pub fn validate_all_crate_shaders() -> Result<KineticShaderSuiteReport, WeslError> {
    let mut reports = Vec::with_capacity(12);
    for flags in SkewedPanelFlags::all_permutations() {
        reports.push(compile_skewed_panel_wesl(flags)?.report);
    }
    let panel_permutations = 4;
    for flags in WipeTransitionFlags::all_permutations() {
        reports.push(compile_wipe_transition_wesl(flags)?.report);
    }
    let wipe_permutations = 4;
    for flags in HalftoneBackdropFlags::all_permutations() {
        reports.push(compile_halftone_backdrop_wesl(flags)?.report);
    }
    let backdrop_permutations = 4;
    let total_permutations = reports.len();
    Ok(KineticShaderSuiteReport {
        panel_permutations,
        wipe_permutations,
        backdrop_permutations,
        total_permutations,
        all_valid: true,
        reports,
    })
}

/// Headless-safe ECS resource summarizing validated WESL shaders and loaded UI materials.
#[derive(Resource, Debug, Clone)]
pub struct KineticUiRegistry {
    /// Offline `naga 30.0.2` validation report across all 12 permutations.
    pub suite_report: KineticShaderSuiteReport,
    /// Number of shader assets added to `Assets<Shader>`.
    pub shader_count: usize,
    /// Number of `UiMaterial` preset assets initialized.
    pub material_preset_count: usize,
}

/// Headless-safe Bevy `0.20.1` plugin registering `CameraChoreographer`, `UiSfxEvent`,
/// all three `UiMaterial` asset stores, and compiled WGSL shaders without requiring a GPU.
#[derive(Debug, Clone, Copy)]
pub struct BevyKineticUiPlugin {
    /// Active kinetic menu design style preset.
    pub style: KineticThemeStyle,
    /// Global motion accessibility mode.
    pub motion_mode: MotionMode,
}

impl Default for BevyKineticUiPlugin {
    fn default() -> Self {
        Self {
            style: KineticThemeStyle::StickerOrbit,
            motion_mode: MotionMode::Standard,
        }
    }
}

impl Plugin for BevyKineticUiPlugin {
    fn build(&self, app: &mut App) {
        let preset = self.style.preset();
        let reduced = self.motion_mode.is_reduced();

        if !app.world().contains_resource::<Assets<Shader>>() {
            app.init_resource::<Assets<Shader>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<SkewedTrapezoidPanelMaterial>>()
        {
            app.init_resource::<Assets<SkewedTrapezoidPanelMaterial>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<KineticWipeTransitionMaterial>>()
        {
            app.init_resource::<Assets<KineticWipeTransitionMaterial>>();
        }
        if !app
            .world()
            .contains_resource::<Assets<HalftoneGhostBackdropMaterial>>()
        {
            app.init_resource::<Assets<HalftoneGhostBackdropMaterial>>();
        }

        let suite_report =
            validate_all_crate_shaders().expect("kinetic UI WESL shaders must validate");
        let panel_compiled = compile_skewed_panel_wesl(SkewedPanelFlags {
            brush_edge: self.style == KineticThemeStyle::PainterlySerif,
            reduced_motion: reduced,
        })
        .expect("skewed panel WESL compilation must succeed");
        let wipe_compiled = compile_wipe_transition_wesl(WipeTransitionFlags {
            brush_shard: true,
            reduced_motion: reduced,
        })
        .expect("wipe transition WESL compilation must succeed");
        let backdrop_compiled = compile_halftone_backdrop_wesl(HalftoneBackdropFlags {
            starburst_grid: self.style == KineticThemeStyle::PunkCutout,
            reduced_motion: reduced,
        })
        .expect("halftone backdrop WESL compilation must succeed");

        {
            let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
            let _ = shaders.add(Shader::from_wgsl(
                panel_compiled.wgsl_source,
                SKEWED_PANEL_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                wipe_compiled.wgsl_source,
                WIPE_TRANSITION_SHADER_ASSET_PATH.to_owned(),
            ));
            let _ = shaders.add(Shader::from_wgsl(
                backdrop_compiled.wgsl_source,
                HALFTONE_BACKDROP_SHADER_ASSET_PATH.to_owned(),
            ));
        }

        {
            let mut panels = app
                .world_mut()
                .resource_mut::<Assets<SkewedTrapezoidPanelMaterial>>();
            let _ = panels.add(SkewedTrapezoidPanelMaterial {
                uniforms: SkewedPanelUniforms::from_preset(&preset),
            });
            let mut wipes = app
                .world_mut()
                .resource_mut::<Assets<KineticWipeTransitionMaterial>>();
            let _ = wipes.add(KineticWipeTransitionMaterial {
                uniforms: KineticWipeUniforms::from_preset(&preset),
            });
            let mut backdrops = app
                .world_mut()
                .resource_mut::<Assets<HalftoneGhostBackdropMaterial>>();
            let _ = backdrops.add(HalftoneGhostBackdropMaterial {
                uniforms: HalftoneBackdropUniforms::from_preset(&preset),
            });
        }

        app.add_message::<UiSfxEvent>()
            .insert_resource(CameraChoreographer::new(preset, self.motion_mode))
            .insert_resource(KineticUiRegistry {
                suite_report,
                shader_count: 3,
                material_preset_count: 3,
            })
            .add_systems(Update, advance_camera_choreography);
    }
}
