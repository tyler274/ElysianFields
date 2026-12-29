//! Stage3D PMX summon rig, 120 Hz shoulder-drape hair contact, AVBD cloth,
//! garter-strap skindentation, wet-cloth coupling, and WESL shader preset wiring.
//!
//! Pure-Rust (`#![forbid(unsafe_code)]`), `wasm32`-clean, and offline-by-default.

use avian_avbd_cloth::{
    AvbdClothMesh, AvbdParams, AvbdSolver, ClothPanelSpec, DistanceConstraint, GarterStrapRig,
    OgcConfig, OgcObstacle, OgcSolver, PinConstraint, SkindentationContactBuffer,
    SoftTissueJiggleChain, ThighCapsuleProxy,
};
use avian_fluid_sim::{
    ClothVertexProxy, ClothWetnessBuffer, WetClothCoupler, WetClothEdge, WetClothParticles,
    WetClothState,
};
use bevy::app::{App, FixedUpdate, Plugin};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::ecs::world::World;
use bevy::math::Vec3;
use bevy::time::{Fixed, Time};
use bevy_wesl_hosiery::{
    ABYSSAL_SHADER_ASSET_PATH, AbyssalFeatureFlags, AbyssalVoidMaterialExtension,
    AbyssalVoidParams, BevyWeslHosieryPlugin, HOSIERY_SHADER_ASSET_PATH, HosieryFeatureFlags,
    HosieryMaterialExtension, HosieryOpticalProfile, SkindentationParams,
    evaluate_abyssal_layer_sample, evaluate_skindentation_profile, evaluate_wetness_albedo,
};
use ef_audio_director::CANONICAL_NARRATOR_FALLBACK_ID;
use ef_hoyo_model_catalog::{
    AvianColliderBlueprint, AvianPhysicsBlueprint, BevyRigBlueprint, BoneBlueprint,
    ColliderShapeBlueprint, CoordinateSpace, JiggleBoneGroup, JiggleSide, RigPhysicsExtraction,
    RigidBodyMode, SemanticTag, SkeletonBlueprint, SkinnedMeshBlueprint, SphereMode, SubmeshSlot,
    build_rig_blueprint, parse_pmx,
};
use ef_hsr_character_materials::{
    BenchmarkCharacterId, BoundRigBundle, CharacterMaterialPreset, HsrMaterialError, all_presets,
    bind_extraction_auto, bind_extraction_to_preset, find_preset_by_slug, preset_for,
};
use ef_vrm_summon_rig_bridge::{
    HAIR_SOLVER_DT, HAIR_SOLVER_HZ, HAIR_SOLVER_STEP_MS, HairContactSolver, HairSupportZoneKind,
    MAT4_IDENTITY, Mat4Cols, PmxSummonRigDescriptor, PmxSummonRigOptions, StageSlot,
    pmx_blueprint_to_summon_rig, quat_from_euler_yxz,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::destination_cues::is_stage_text_spoiler_safe_ascii;

/// Canonical Commercial narrator fallback UUID preserved for the frame narrator.
pub const STAGE3D_NARRATOR_FALLBACK_UUID: &str = CANONICAL_NARRATOR_FALLBACK_ID;

/// Canonical showcase fixed simulation rate in Hertz (120 Hz).
pub const STAGE3D_PHYSICS_FIXED_HZ: f64 = HAIR_SOLVER_HZ;

/// Canonical showcase fixed timestep in seconds (`1 / 120` s).
pub const STAGE3D_PHYSICS_FIXED_DT: f32 = HAIR_SOLVER_DT;

/// Spatial-hash table capacity for per-actor wet-cloth coupling.
const WET_CLOTH_HASH_TABLE_SIZE: usize = 64;

/// Maximum penetration tolerance reported as zero-clearance (1e-4 m).
const PENETRATION_EPSILON_M: f32 = 1.0e-4;

/// Ordered [`FixedUpdate`] sets registered by [`Stage3dPhysicsShowcasePlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage3dPhysicsSystemSet {
    /// Step 120 Hz shoulder-drape hair-contact solvers.
    StepHairContact,
    /// Step AVBD cloth panels, OGC projection, garter straps, and soft-tissue jiggle.
    StepClothAndJiggle,
    /// Step two-way fluid/snow wet-cloth coupling and clamp wetness to `[0.0, 1.0]`.
    CoupleWetCloth,
    /// Refresh per-actor telemetry components and global summary resource.
    UpdateTelemetry,
}

/// Errors produced when binding Stage3D PMX actors or running showcase validation.
#[derive(Debug, Error)]
pub enum Stage3dPmxError {
    /// PMX binary parse failure.
    #[error("pmx parse error for `{actor_id}`: {message}")]
    PmxParse {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Underlying parser error message.
        message: String,
    },
    /// Rig blueprint conversion error.
    #[error("rig blueprint error for `{actor_id}`: {message}")]
    Blueprint {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Underlying blueprint error message.
        message: String,
    },
    /// Summon rig descriptor bridge error.
    #[error("summon rig bridge error for `{actor_id}`: {message}")]
    SummonBridge {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Underlying summon rig bridge error message.
        message: String,
    },
    /// Character material preset binding error.
    #[error("character material error for `{actor_id}`: {source}")]
    Material {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Underlying material preset error.
        #[source]
        source: HsrMaterialError,
    },
    /// AVBD cloth or garter-strap solver error.
    #[error("cloth solver error for `{actor_id}`: {message}")]
    Cloth {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Underlying cloth error message.
        message: String,
    },
    /// Wet-cloth coupling configuration or step error.
    #[error("wet-cloth error for `{actor_id}`: {message}")]
    WetCloth {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Underlying fluid simulation error message.
        message: String,
    },
    /// WESL material extension descriptor validation error.
    #[error("shader descriptor error for `{actor_id}`: {message}")]
    Shader {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Underlying shader parameter error message.
        message: String,
    },
    /// Early-volume Spoiler Firewall rejection.
    #[error("spoiler firewall blocked Stage3D actor `{actor_id}`: {reason}")]
    SpoilerFirewall {
        /// Stage3D actor identifier.
        actor_id: String,
        /// Rejection reason.
        reason: String,
    },
}

/// Canonical Stage3D physics showcase cast roster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stage3dShowcaseCastMember {
    /// Overall frame narrator preserving Commercial narrator fallback UUID.
    AeonAha,
    /// HSR Kafka (15-20D sheer hosiery, taut-bridge diagonal garters).
    Kafka,
    /// HSR Firefly (20-30D matte silk tights).
    Firefly,
    /// HSR The Herta (15-20D sheer + scalloped cosmic lace cuff + garter band).
    TheHerta,
    /// HSR Bronya (60-80D opaque Belobog microfiber, snow melt tuning).
    Bronya,
    /// Genshin Escoffier (articulated garter belt + lace cuff skindentation).
    Escoffier,
    /// Genshin Skirk (7-layer parallax starry-void abyssal limbs).
    Skirk,
    /// ZZZ Remielle (two-zone scalloped floral lace, sheer tulle sleeve, garters).
    Remielle,
}

impl Stage3dShowcaseCastMember {
    /// Full deterministic showcase cast roster (8 actors).
    pub const ALL: [Self; 8] = [
        Self::AeonAha,
        Self::Kafka,
        Self::Firefly,
        Self::TheHerta,
        Self::Bronya,
        Self::Escoffier,
        Self::Skirk,
        Self::Remielle,
    ];

    /// Stable snake_case Stage3D actor identifier.
    #[must_use]
    pub const fn actor_id(self) -> &'static str {
        match self {
            Self::AeonAha => "aeon_aha",
            Self::Kafka => "kafka",
            Self::Firefly => "firefly",
            Self::TheHerta => "the_herta",
            Self::Bronya => "bronya",
            Self::Escoffier => "escoffier",
            Self::Skirk => "skirk",
            Self::Remielle => "remielle",
        }
    }

    /// Spoiler-safe pure-ASCII display name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::AeonAha => "Aeon Aha",
            Self::Kafka => "Kafka",
            Self::Firefly => "Firefly",
            Self::TheHerta => "The Herta",
            Self::Bronya => "Bronya",
            Self::Escoffier => "Escoffier",
            Self::Skirk => "Skirk",
            Self::Remielle => "Remielle",
        }
    }

    /// Matching `ef-hsr-character-materials` benchmark preset ID, when registered.
    #[must_use]
    pub const fn preset_id(self) -> Option<BenchmarkCharacterId> {
        match self {
            Self::AeonAha => None,
            Self::Kafka => Some(BenchmarkCharacterId::Kafka),
            Self::Firefly => Some(BenchmarkCharacterId::Firefly),
            Self::TheHerta => Some(BenchmarkCharacterId::TheHerta),
            Self::Bronya => Some(BenchmarkCharacterId::Bronya),
            Self::Escoffier => Some(BenchmarkCharacterId::Escoffier),
            Self::Skirk => Some(BenchmarkCharacterId::Skirk),
            Self::Remielle => Some(BenchmarkCharacterId::Remielle),
        }
    }

    /// Default Stage3D blocking slot for deterministic showcase layouts.
    #[must_use]
    pub const fn default_stage_slot(self) -> StageSlot {
        match self {
            Self::AeonAha => StageSlot::OffstageNarrator,
            Self::Kafka => StageSlot::Center,
            Self::Firefly => StageSlot::StageLeft,
            Self::TheHerta => StageSlot::StageRight,
            Self::Bronya => StageSlot::StageLeft,
            Self::Escoffier => StageSlot::Center,
            Self::Skirk => StageSlot::StageRight,
            Self::Remielle => StageSlot::Center,
        }
    }

    /// Returns `true` when this actor is the canonical frame narrator.
    #[must_use]
    pub const fn is_frame_narrator(self) -> bool {
        matches!(self, Self::AeonAha)
    }

    /// Returns the Commercial narrator fallback UUID preserved for voice gating.
    #[must_use]
    pub const fn commercial_narrator_fallback_uuid(self) -> &'static str {
        STAGE3D_NARRATOR_FALLBACK_UUID
    }

    /// Relative `.pmx` path inside the optional offline HoYoverse model mirror.
    #[must_use]
    pub const fn offline_mirror_rel_path(self) -> &'static str {
        match self {
            Self::AeonAha => "hsr/chars/Aeon \u{2605} Aha/Aeon \u{2605} Aha/Aha.pmx",
            Self::Kafka => "hsr/chars/Kafka/\u{5361}\u{8299}\u{5361}.pmx",
            Self::Firefly => "hsr/chars/Firefly/Firefly_skin/Firefly.pmx",
            Self::TheHerta => {
                "hsr/chars/The Herta/\u{661f}\u{7a79}\u{94c1}\u{9053}\u{2014}\u{9ed1}\u{5854}2.pmx"
            }
            Self::Bronya => "hsr/chars/Bronya/\u{5e03}\u{6d1b}\u{59ae}\u{5a05} 1.0.pmx",
            Self::Escoffier => "gi/chars/Escoffier/Escoffier.pmx",
            Self::Skirk => "gi/chars/Skirk/Skirk/\u{4e1d}\u{67ef}\u{514b}.pmx",
            Self::Remielle => "zzz/chars/Remielle/Remielle/Remielle.pmx",
        }
    }
}

/// Ambient moisture exposure mode driving two-way `avian-fluid-sim` wet-cloth coupling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WetExposureMode {
    /// Dry interior stage: zero incoming moisture particles.
    #[default]
    Dry,
    /// Liquid rain/mist particles bathing the actor's cloth vertices.
    RainMist,
    /// Snow/granular particles melting into the actor's cloth vertices.
    SnowDrift,
}

/// Global configuration resource for [`Stage3dPhysicsShowcasePlugin`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stage3dPhysicsShowcaseConfig {
    /// Fixed timestep in seconds (`1/120` s).
    pub fixed_dt: f32,
    /// Global gravity vector in m/s^2.
    pub gravity: Vec3,
    /// Active ambient moisture exposure for wet-cloth coupling.
    pub wet_exposure: WetExposureMode,
    /// Enables `REDUCED_MOTION` drift scaling for abyssal parallax shaders.
    pub reduced_motion: bool,
    /// Enables live Solari HDR gain flag in shader descriptor metadata.
    pub solari_live: bool,
    /// Head yaw oscillation amplitude (radians) applied during showcase ticks.
    pub head_sway_amplitude_rad: f32,
    /// Maximum unlocked book ordinal for Spoiler Firewall checks.
    pub max_unlocked_book: u32,
}

impl Default for Stage3dPhysicsShowcaseConfig {
    fn default() -> Self {
        Self {
            fixed_dt: STAGE3D_PHYSICS_FIXED_DT,
            gravity: Vec3::new(0.0, -9.81, 0.0),
            wet_exposure: WetExposureMode::Dry,
            reduced_motion: false,
            solari_live: false,
            head_sway_amplitude_rad: 0.08,
            max_unlocked_book: 1,
        }
    }
}

/// Serializable descriptor wrapping `bevy-wesl-hosiery` shader metadata for an actor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage3dHosieryShaderDescriptor {
    /// Embedded shader URI (`HOSIERY_SHADER_ASSET_PATH`).
    pub shader_asset_path: String,
    /// Feature flags applied to `hosiery_skindentation.wesl`.
    pub feature_flags: HosieryFeatureFlags,
    /// Validated hosiery optical profile.
    pub optical_profile: HosieryOpticalProfile,
    /// Validated garter/cuff skindentation parameters.
    pub skindentation: SkindentationParams,
    /// Reference skindentation displacement evaluated under the strap center.
    pub center_displacement_norm: f32,
    /// Reference wet-cloth albedo scale at the actor's latest mean wetness.
    pub wetness_diffuse_scale: f32,
}

/// Serializable descriptor wrapping `bevy-wesl-hosiery` abyssal void parallax metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage3dAbyssalShaderDescriptor {
    /// Embedded shader URI (`ABYSSAL_SHADER_ASSET_PATH`).
    pub shader_asset_path: String,
    /// Feature flags applied to `abyssal_void_parallax.wesl`.
    pub feature_flags: AbyssalFeatureFlags,
    /// Validated abyssal void parameters.
    pub params: AbyssalVoidParams,
    /// Latest evaluated nebula density sample across the deepest shell.
    pub deepest_nebula_density: f32,
    /// Latest evaluated starfield intensity sample across the deepest shell.
    pub deepest_star_intensity: f32,
}

/// Semantic role for a bound Stage3D physics actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stage3dActorRole {
    /// Overall frame narrator preserving Commercial narrator fallback UUID.
    FrameNarrator,
    /// Onstage character actor driven by calibrated material/physics presets.
    StagePerformer,
}

/// Live per-actor telemetry component updated every 120 Hz `FixedUpdate` tick.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage3dActorTelemetry {
    /// Stable Stage3D actor identifier.
    pub actor_id: String,
    /// Spoiler-safe display name.
    pub display_name: String,
    /// Role classification (`FrameNarrator` for `Aeon Aha`, `StagePerformer` otherwise).
    pub role: Stage3dActorRole,
    /// Preserved Commercial narrator fallback UUID.
    pub narrator_fallback_uuid: String,
    /// Matched benchmark preset ID, when bound to `ef-hsr-character-materials`.
    pub preset_id: Option<BenchmarkCharacterId>,
    /// Cumulative 120 Hz ticks completed for this actor.
    pub tick_count: u64,
    /// True when all hair/cloth/jiggle/wetness state values are finite.
    pub all_finite: bool,
    /// Number of active hair contact solver strands.
    pub hair_strand_count: usize,
    /// Maximum hair pivot attachment error (meters).
    pub hair_max_pivot_error_m: f32,
    /// Maximum hair segment length error (meters).
    pub hair_max_length_error_m: f32,
    /// Maximum inward hair-to-torso penetration depth (`0.0` = zero penetration).
    pub max_hair_penetration_m: f32,
    /// Maximum inward garment-to-capsule penetration depth (`0.0` = zero penetration).
    pub max_cloth_penetration_m: f32,
    /// Number of active garter-strap rigs.
    pub garter_rig_count: usize,
    /// Peak garter skindentation pressure in `[0.0, 1.0]`.
    pub peak_skindentation_pressure: f32,
    /// Maximum skin trough indentation depth under garter straps (meters).
    pub max_trough_depth_m: f32,
    /// Maximum adjacent soft-tissue bulge weight (meters).
    pub max_bulge_weight_m: f32,
    /// Number of active soft-tissue jiggle chains.
    pub jiggle_chain_count: usize,
    /// Number of active abyssal void parallax layers (`7` for Skirk, `0` otherwise).
    pub abyssal_layer_count: u32,
    /// True when abyssal void emission and parallax sampling are active.
    pub abyssal_active: bool,
    /// Minimum per-vertex wetness recorded on the latest step (`[0.0, 1.0]`).
    pub min_wetness: f32,
    /// Mean per-vertex wetness recorded on the latest step (`[0.0, 1.0]`).
    pub mean_wetness: f32,
    /// Peak per-vertex wetness recorded on the latest step (`[0.0, 1.0]`).
    pub max_wetness: f32,
    /// Total absorbed water mass across cloth vertices (kg).
    pub total_water_mass_kg: f32,
    /// True when display name and actor ID pass early-volume Spoiler Firewall checks.
    pub spoiler_safe: bool,
}

impl Stage3dActorTelemetry {
    /// Returns `true` when this actor is the canonical frame narrator (`Aeon Aha`).
    #[must_use]
    pub const fn is_frame_narrator(&self) -> bool {
        matches!(self.role, Stage3dActorRole::FrameNarrator)
    }
}

/// Global summary resource aggregated across all Stage3D physics actors each tick.
#[derive(Resource, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Stage3dShowcaseTelemetrySummary {
    /// Total ticks completed since plugin start.
    pub ticks: u64,
    /// Number of bound Stage3D physics actors.
    pub actor_count: usize,
    /// Number of `ef-hsr-character-materials` presets registered and validated (15).
    pub registered_preset_count: usize,
    /// True when every actor reports finite transforms and solver states.
    pub all_finite: bool,
    /// True when every actor passes early-volume Spoiler Firewall checks.
    pub all_spoiler_safe: bool,
    /// Worst hair penetration across all actors (meters; `0.0` = clean).
    pub max_hair_penetration_m: f32,
    /// Worst garment penetration across all actors (meters; `0.0` = clean).
    pub max_cloth_penetration_m: f32,
    /// Peak garter skindentation pressure observed across all actors.
    pub peak_skindentation_pressure: f32,
    /// Maximum abyssal void parallax layer count active on any actor.
    pub max_abyssal_layer_count: u32,
    /// Peak cloth wetness across all actors (always clamped in `[0.0, 1.0]`).
    pub max_wetness: f32,
}

/// Complete Stage3D PMX actor physics and shader binding component.
#[derive(Component, Debug, Clone)]
pub struct Stage3dPmxActorBinding {
    /// Stable Stage3D actor identifier.
    pub actor_id: String,
    /// Spoiler-safe display name.
    pub display_name: String,
    /// True when this actor is the canonical frame narrator (`Aeon Aha`).
    pub is_frame_narrator: bool,
    /// Preserved Commercial narrator fallback UUID.
    pub narrator_fallback_uuid: String,
    /// Pure-data summon rig descriptor converted via `pmx_blueprint_to_summon_rig`.
    pub summon_rig: PmxSummonRigDescriptor,
    /// Character material/rigging bundle from `ef-hsr-character-materials`.
    pub material_bundle: BoundRigBundle,
    /// Active 120 Hz shoulder-drape hair-contact solver.
    pub hair_solver: HairContactSolver,
    /// Skeleton matrix palette stepped by `hair_solver`.
    pub hair_palette: Vec<Mat4Cols>,
    /// Bone index driving skull rotation (if found).
    pub head_bone_index: usize,
    /// Simulated AVBD garment or thigh-wrap cloth mesh.
    pub cloth_mesh: AvbdClothMesh,
    /// OGC obstacles coupled with `cloth_mesh`.
    pub cloth_obstacles: Vec<OgcObstacle>,
    /// OGC solver parameters.
    pub ogc_config: OgcConfig,
    /// Articulated garter-strap rigs bound to limb capsule proxies.
    pub garter_rigs: Vec<GarterStrapRig>,
    /// Limb capsule proxies paired with `garter_rigs`.
    pub thigh_capsules: Vec<ThighCapsuleProxy>,
    /// Latest exported garter skindentation contact buffer.
    pub skindentation_buffer: SkindentationContactBuffer,
    /// Energy-decaying 120 Hz secondary-motion jiggle chains.
    pub jiggle_chains: Vec<SoftTissueJiggleChain>,
    /// Two-way spatial-hash wet-cloth coupler.
    pub wet_cloth_coupler: WetClothCoupler,
    /// Edge connectivity for capillary wicking across `cloth_mesh`.
    pub wet_cloth_edges: Vec<WetClothEdge>,
    /// Persistent per-vertex wetness, mass, and drag state.
    pub wet_cloth_state: WetClothState,
    /// Latest exported `@if(WET_CLOTH)` wetness buffer.
    pub wetness_buffer: ClothWetnessBuffer,
    /// Active `bevy-wesl-hosiery` shader descriptor (when hosiery/skindent applies).
    pub hosiery_shader_desc: Option<Stage3dHosieryShaderDescriptor>,
    /// Validated Bevy `HosieryMaterialExtension` asset payload.
    pub hosiery_extension: Option<HosieryMaterialExtension>,
    /// Active `bevy-wesl-hosiery` abyssal void shader descriptor (e.g. Skirk).
    pub abyssal_shader_desc: Option<Stage3dAbyssalShaderDescriptor>,
    /// Validated Bevy `AbyssalVoidMaterialExtension` asset payload.
    pub abyssal_extension: Option<AbyssalVoidMaterialExtension>,
    /// Cumulative simulation time in milliseconds.
    pub sim_time_ms: f64,
    /// Cumulative 120 Hz step count.
    pub tick_count: u64,
}

impl Stage3dPmxActorBinding {
    /// Builds a validated [`Stage3dPmxActorBinding`] directly from a parsed
    /// `ef_hoyo_model_catalog::BevyRigBlueprint`.
    pub fn from_blueprint(
        actor_id: impl Into<String>,
        display_name: impl Into<String>,
        stage_slot: StageSlot,
        object_id: u64,
        is_frame_narrator: bool,
        preset_override: Option<CharacterMaterialPreset>,
        blueprint: &BevyRigBlueprint,
    ) -> Result<Self, Stage3dPmxError> {
        let actor_id = actor_id.into();
        let display_name = display_name.into();
        ensure_spoiler_safe(&actor_id, &display_name)?;

        let options = PmxSummonRigOptions {
            actor_id: actor_id.clone(),
            display_name: display_name.clone(),
            object_id,
            stage_slot,
            requested_scale: 1.0,
            unit_scale_to_meters: None,
        };
        let summon_rig = pmx_blueprint_to_summon_rig(blueprint, &options).map_err(|err| {
            Stage3dPmxError::SummonBridge {
                actor_id: actor_id.clone(),
                message: err.to_string(),
            }
        })?;

        let preset_opt = preset_override.or_else(|| {
            if is_frame_narrator {
                None
            } else {
                find_preset_by_slug(&actor_id).or_else(|| find_preset_by_slug(&display_name))
            }
        });

        let material_bundle = match preset_opt.as_ref() {
            Some(preset) => bind_extraction_to_preset(&blueprint.extraction, preset),
            None => bind_extraction_auto(&actor_id, &blueprint.extraction),
        }
        .map_err(|source| Stage3dPmxError::Material {
            actor_id: actor_id.clone(),
            source,
        })?;

        let hair_solver =
            HairContactSolver::from_rig_blueprint(blueprint, summon_rig.unit_scale_to_meters);
        let bone_count = blueprint.skeleton.bones.len().max(1);
        let hair_palette = vec![MAT4_IDENTITY; bone_count];
        let head_bone_index = find_head_bone_index(blueprint);

        let mut garter_rigs = material_bundle.garter_strap_rigs.clone();
        let thigh_capsules = material_bundle.thigh_capsules.clone();
        let (cloth_mesh, cloth_obstacles, wet_cloth_edges) =
            build_actor_cloth_and_obstacles(&actor_id, &garter_rigs, &thigh_capsules)?;

        let skindentation_buffer =
            if let (Some(rig), Some(capsule)) = (garter_rigs.first_mut(), thigh_capsules.first()) {
                rig.cached_centerline =
                    rig.evaluate_centerline(capsule)
                        .map_err(|err| Stage3dPmxError::Cloth {
                            actor_id: actor_id.clone(),
                            message: err.to_string(),
                        })?;
                rig.compute_skindentation_buffer(
                    0,
                    &cloth_mesh.solver.positions,
                    &cloth_mesh.rest_positions,
                    &cloth_mesh.triangles,
                    capsule,
                )
                .map_err(|err| Stage3dPmxError::Cloth {
                    actor_id: actor_id.clone(),
                    message: err.to_string(),
                })?
            } else {
                SkindentationContactBuffer::default()
            };

        let jiggle_chains = material_bundle.jiggle_chains.clone();

        let wet_cloth_config = material_bundle.wet_cloth_config;
        let wet_cloth_coupler = WetClothCoupler::new(wet_cloth_config, WET_CLOTH_HASH_TABLE_SIZE)
            .map_err(|err| Stage3dPmxError::WetCloth {
            actor_id: actor_id.clone(),
            message: err.to_string(),
        })?;
        let wet_cloth_state = WetClothState::with_vertex_count(cloth_mesh.solver.positions.len());
        let wetness_buffer = wet_cloth_coupler.export_buffer(&wet_cloth_state);

        let (hosiery_shader_desc, hosiery_extension) =
            build_hosiery_descriptor(&actor_id, preset_opt.as_ref(), false, false)?;
        let (abyssal_shader_desc, abyssal_extension) =
            build_abyssal_descriptor(&actor_id, preset_opt.as_ref(), false, false)?;

        Ok(Self {
            actor_id,
            display_name,
            is_frame_narrator,
            narrator_fallback_uuid: STAGE3D_NARRATOR_FALLBACK_UUID.to_owned(),
            summon_rig,
            material_bundle,
            hair_solver,
            hair_palette,
            head_bone_index,
            cloth_mesh,
            cloth_obstacles,
            ogc_config: OgcConfig::default(),
            garter_rigs,
            thigh_capsules,
            skindentation_buffer,
            jiggle_chains,
            wet_cloth_coupler,
            wet_cloth_edges,
            wet_cloth_state,
            wetness_buffer,
            hosiery_shader_desc,
            hosiery_extension,
            abyssal_shader_desc,
            abyssal_extension,
            sim_time_ms: 0.0,
            tick_count: 0,
        })
    }

    /// Parses raw offline PMX 2.0/2.1 bytes and constructs a [`Stage3dPmxActorBinding`].
    pub fn from_pmx_bytes(
        actor_id: impl Into<String>,
        display_name: impl Into<String>,
        stage_slot: StageSlot,
        object_id: u64,
        is_frame_narrator: bool,
        preset_override: Option<CharacterMaterialPreset>,
        pmx_bytes: &[u8],
    ) -> Result<Self, Stage3dPmxError> {
        let actor_id = actor_id.into();
        let model = parse_pmx(pmx_bytes).map_err(|err| Stage3dPmxError::PmxParse {
            actor_id: actor_id.clone(),
            message: err.to_string(),
        })?;
        let blueprint = build_rig_blueprint(&model).map_err(|err| Stage3dPmxError::Blueprint {
            actor_id: actor_id.clone(),
            message: err.to_string(),
        })?;
        Self::from_blueprint(
            actor_id,
            display_name,
            stage_slot,
            object_id,
            is_frame_narrator,
            preset_override,
            &blueprint,
        )
    }

    /// Constructs a deterministic synthetic binding for any showcase cast member
    /// when running headless without external `.pmx` files on disk.
    pub fn from_cast_member(
        member: Stage3dShowcaseCastMember,
        object_id: u64,
    ) -> Result<Self, Stage3dPmxError> {
        let blueprint = build_synthetic_rig_blueprint(member);
        let preset_override = member.preset_id().map(preset_for);
        Self::from_blueprint(
            member.actor_id(),
            member.display_name(),
            member.default_stage_slot(),
            object_id,
            member.is_frame_narrator(),
            preset_override,
            &blueprint,
        )
    }

    /// Advances hair contact, AVBD cloth, OGC projection, garter skindentation,
    /// soft-tissue jiggle, and two-way wet-cloth coupling by one fixed 120 Hz tick.
    pub fn step_fixed(&mut self, config: &Stage3dPhysicsShowcaseConfig) -> Stage3dActorTelemetry {
        let dt = if config.fixed_dt.is_finite() && config.fixed_dt > 1.0e-5 {
            config.fixed_dt
        } else {
            STAGE3D_PHYSICS_FIXED_DT
        };
        let step_ms = HAIR_SOLVER_STEP_MS;
        self.sim_time_ms += step_ms;
        self.tick_count = self.tick_count.saturating_add(1);

        // 1. Step 120 Hz shoulder-drape hair-contact solver.
        let t_secs = (self.sim_time_ms * 0.001) as f32;
        let yaw = config.head_sway_amplitude_rad * (t_secs * 1.6).sin();
        let pitch = (config.head_sway_amplitude_rad * 0.35) * (t_secs * 0.9).cos();
        let head_quat = quat_from_euler_yxz(yaw, pitch, 0.0);
        let head_matrix = MAT4_IDENTITY;
        self.hair_solver
            .apply_with_head_pose(self.sim_time_ms, head_quat, &mut self.hair_palette);
        let hair_metrics = self
            .hair_solver
            .check_attachment_and_lengths(&self.hair_palette, head_matrix);
        let max_hair_penetration_m = compute_max_hair_penetration(&self.hair_solver);

        // 2. Step AVBD cloth + OGC penetration-free projection.
        self.cloth_mesh.solver.params.gravity = config.gravity;
        let stats = self
            .cloth_mesh
            .solver
            .step(dt, &self.cloth_obstacles, Some(&self.ogc_config));
        self.cloth_mesh.last_stats = stats;
        let ogc = OgcSolver::new(self.ogc_config);
        let pinned = self.cloth_mesh.solver.hard_pinned_mask().to_vec();
        let mut contacts = Vec::new();
        let _ = ogc.project_penetration_free(
            &mut self.cloth_mesh.solver.positions,
            &self.cloth_mesh.solver.prev_positions,
            &pinned,
            &self.cloth_obstacles,
            &mut contacts,
        );
        self.cloth_mesh.solver.sync_velocities_after_projection(dt);

        let max_cloth_penetration_m =
            compute_max_cloth_penetration(&self.cloth_mesh.solver.positions, &self.cloth_obstacles);

        // 3. Evaluate garter strap centerlines & skindentation contact buffer.
        if let (Some(rig), Some(capsule)) =
            (self.garter_rigs.first_mut(), self.thigh_capsules.first())
        {
            if let Ok(centerline) = rig.evaluate_centerline(capsule) {
                rig.cached_centerline = centerline;
            }
            if let Ok(buf) = rig.compute_skindentation_buffer(
                self.tick_count,
                &self.cloth_mesh.solver.positions,
                &self.cloth_mesh.rest_positions,
                &self.cloth_mesh.triangles,
                capsule,
            ) {
                self.skindentation_buffer = buf;
            }
        }

        // 4. Advance energy-decaying 120 Hz soft-tissue jiggle chains.
        let mut jiggle_finite = true;
        for chain in &mut self.jiggle_chains {
            let _reset = chain.step(dt);
            for node in &chain.nodes {
                jiggle_finite &= node.position.is_finite() && node.velocity.is_finite();
            }
        }

        // 5. Couple cloth vertex proxies two-way with ambient fluid/snow particles.
        let proxies = build_vertex_proxies(&self.cloth_mesh);
        let mut moisture = synthesize_moisture_particles(config.wet_exposure, &proxies);
        let gravity_arr = config.gravity.to_array();
        if let Ok(buf) = self.wet_cloth_coupler.couple_step(
            dt,
            gravity_arr,
            WetClothParticles {
                positions: &moisture.positions,
                velocities: &mut moisture.velocities,
                masses: &moisture.masses,
                is_snow: moisture.is_snow,
            },
            &proxies,
            &self.wet_cloth_edges,
            &mut self.wet_cloth_state,
        ) {
            self.wetness_buffer = buf;
        }

        // 6. Refresh shader descriptors reflecting wetness and abyssal drift time.
        let (min_wetness, mean_wetness, max_wetness, wetness_finite) =
            summarize_wetness(&self.wetness_buffer);
        if let Some(desc) = &mut self.hosiery_shader_desc {
            desc.optical_profile.wetness = mean_wetness;
            let wet_resp = evaluate_wetness_albedo(
                desc.optical_profile.fabric_color,
                mean_wetness,
                desc.feature_flags.wet_cloth,
            );
            let denom = desc.optical_profile.fabric_color[0].max(1.0e-5);
            let ratio = wet_resp.diffuse_albedo[0] / denom;
            desc.wetness_diffuse_scale = if ratio.is_finite() {
                ratio.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        let mut abyssal_finite = true;
        if let Some(desc) = &mut self.abyssal_shader_desc {
            desc.feature_flags.reduced_motion = config.reduced_motion;
            desc.feature_flags.solari_live = config.solari_live;
            let sample = evaluate_abyssal_layer_sample(
                [0.42, 0.58],
                [0.18, -0.12, 0.97],
                desc.params.layer_count.saturating_sub(1),
                t_secs,
                &desc.params,
                config.reduced_motion,
            );
            desc.deepest_nebula_density = sample.nebula_density;
            desc.deepest_star_intensity = sample.star_intensity;
            abyssal_finite = sample.nebula_density.is_finite() && sample.star_intensity.is_finite();
        }

        let cloth_finite = self
            .cloth_mesh
            .solver
            .positions
            .iter()
            .all(|p| p.is_finite());
        let skindent_finite = self.skindentation_buffer.peak_pressure.is_finite()
            && self.skindentation_buffer.max_trough_depth.is_finite()
            && self.skindentation_buffer.max_bulge_weight.is_finite();
        let all_finite = hair_metrics.all_finite
            && cloth_finite
            && jiggle_finite
            && wetness_finite
            && skindent_finite
            && abyssal_finite;

        let abyssal_layer_count = self
            .abyssal_shader_desc
            .as_ref()
            .map_or(0, |d| d.params.layer_count);
        let spoiler_safe = is_stage_text_spoiler_safe_ascii(&self.actor_id)
            && is_stage_text_spoiler_safe_ascii(&self.display_name);

        Stage3dActorTelemetry {
            actor_id: self.actor_id.clone(),
            display_name: self.display_name.clone(),
            role: if self.is_frame_narrator {
                Stage3dActorRole::FrameNarrator
            } else {
                Stage3dActorRole::StagePerformer
            },
            narrator_fallback_uuid: self.narrator_fallback_uuid.clone(),
            preset_id: self.material_bundle.preset_id,
            tick_count: self.tick_count,
            all_finite,
            hair_strand_count: self.hair_solver.strands().len(),
            hair_max_pivot_error_m: hair_metrics.max_pivot_error_m,
            hair_max_length_error_m: hair_metrics.max_length_error_m,
            max_hair_penetration_m,
            max_cloth_penetration_m,
            garter_rig_count: self.garter_rigs.len(),
            peak_skindentation_pressure: if self.skindentation_buffer.peak_pressure.is_finite() {
                self.skindentation_buffer.peak_pressure.clamp(0.0, 1.0)
            } else {
                0.0
            },
            max_trough_depth_m: if self.skindentation_buffer.max_trough_depth.is_finite() {
                self.skindentation_buffer.max_trough_depth.max(0.0)
            } else {
                0.0
            },
            max_bulge_weight_m: if self.skindentation_buffer.max_bulge_weight.is_finite() {
                self.skindentation_buffer.max_bulge_weight.max(0.0)
            } else {
                0.0
            },
            jiggle_chain_count: self.jiggle_chains.len(),
            abyssal_layer_count,
            abyssal_active: abyssal_layer_count > 0 && abyssal_finite,
            min_wetness,
            mean_wetness,
            max_wetness,
            total_water_mass_kg: if self.wetness_buffer.total_water_mass.is_finite() {
                self.wetness_buffer.total_water_mass.max(0.0)
            } else {
                0.0
            },
            spoiler_safe,
        }
    }

    /// Returns a snapshot [`Stage3dActorTelemetry`] without advancing physics state.
    #[must_use]
    pub fn snapshot_telemetry(&self, _max_unlocked_book: u32) -> Stage3dActorTelemetry {
        let (min_wetness, mean_wetness, max_wetness, wetness_finite) =
            summarize_wetness(&self.wetness_buffer);
        let abyssal_layer_count = self
            .abyssal_shader_desc
            .as_ref()
            .map_or(0, |d| d.params.layer_count);
        let cloth_finite = self
            .cloth_mesh
            .solver
            .positions
            .iter()
            .all(|p| p.is_finite());
        let hair_metrics = self
            .hair_solver
            .check_attachment_and_lengths(&self.hair_palette, MAT4_IDENTITY);
        let spoiler_safe = is_stage_text_spoiler_safe_ascii(&self.actor_id)
            && is_stage_text_spoiler_safe_ascii(&self.display_name);

        Stage3dActorTelemetry {
            actor_id: self.actor_id.clone(),
            display_name: self.display_name.clone(),
            role: if self.is_frame_narrator {
                Stage3dActorRole::FrameNarrator
            } else {
                Stage3dActorRole::StagePerformer
            },
            narrator_fallback_uuid: self.narrator_fallback_uuid.clone(),
            preset_id: self.material_bundle.preset_id,
            tick_count: self.tick_count,
            all_finite: hair_metrics.all_finite && cloth_finite && wetness_finite,
            hair_strand_count: self.hair_solver.strands().len(),
            hair_max_pivot_error_m: hair_metrics.max_pivot_error_m,
            hair_max_length_error_m: hair_metrics.max_length_error_m,
            max_hair_penetration_m: compute_max_hair_penetration(&self.hair_solver),
            max_cloth_penetration_m: compute_max_cloth_penetration(
                &self.cloth_mesh.solver.positions,
                &self.cloth_obstacles,
            ),
            garter_rig_count: self.garter_rigs.len(),
            peak_skindentation_pressure: self.skindentation_buffer.peak_pressure.clamp(0.0, 1.0),
            max_trough_depth_m: self.skindentation_buffer.max_trough_depth.max(0.0),
            max_bulge_weight_m: self.skindentation_buffer.max_bulge_weight.max(0.0),
            jiggle_chain_count: self.jiggle_chains.len(),
            abyssal_layer_count,
            abyssal_active: abyssal_layer_count > 0,
            min_wetness,
            mean_wetness,
            max_wetness,
            total_water_mass_kg: self.wetness_buffer.total_water_mass.max(0.0),
            spoiler_safe,
        }
    }
}

/// Validates and returns all 15 calibrated character presets from `ef-hsr-character-materials`.
pub fn validated_character_presets() -> Result<Vec<CharacterMaterialPreset>, HsrMaterialError> {
    let presets = all_presets();
    for preset in &presets {
        preset.validate()?;
    }
    Ok(presets)
}

/// Looks up a calibrated character preset by viewer slug or actor ID.
#[must_use]
pub fn resolve_character_preset(slug_or_actor_id: &str) -> Option<CharacterMaterialPreset> {
    find_preset_by_slug(slug_or_actor_id)
}

/// Spawns the deterministic Stage3D showcase cast (`Aeon Aha`, `Kafka`, `Firefly`,
/// `The Herta`, `Bronya`, `Escoffier`, `Skirk`, `Remielle`) into `world`.
pub fn spawn_stage3d_showcase_cast(
    world: &mut World,
    members: &[Stage3dShowcaseCastMember],
) -> Result<Vec<Entity>, Stage3dPmxError> {
    let max_unlocked_book = world
        .get_resource::<Stage3dPhysicsShowcaseConfig>()
        .map_or(1, |cfg| cfg.max_unlocked_book);
    let mut entities = Vec::with_capacity(members.len());
    for (idx, member) in members.iter().enumerate() {
        let binding = Stage3dPmxActorBinding::from_cast_member(*member, (idx + 1) as u64)?;
        let telemetry = binding.snapshot_telemetry(max_unlocked_book);
        let entity = world.spawn((binding, telemetry)).id();
        entities.push(entity);
    }
    Ok(entities)
}

/// Headless-safe Bevy `0.20.1` plugin wiring synchronized 120 Hz Stage3D PMX hair contact,
/// AVBD cloth, garter skindentation, soft-tissue jiggle, wet-cloth coupling, and optional
/// `BevyWeslHosieryPlugin` shader asset registration.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stage3dPhysicsShowcasePlugin {
    /// When `true`, also registers `BevyWeslHosieryPlugin` and validates all 12 WESL permutations.
    pub register_wesl_assets: bool,
}

impl Stage3dPhysicsShowcasePlugin {
    /// Creates a showcase plugin that also compiles and registers WESL shader assets.
    #[must_use]
    pub const fn with_wesl_assets() -> Self {
        Self {
            register_wesl_assets: true,
        }
    }
}

impl Plugin for Stage3dPhysicsShowcasePlugin {
    fn build(&self, app: &mut App) {
        if self.register_wesl_assets {
            app.add_plugins(BevyWeslHosieryPlugin::default());
        }
        let preset_count = all_presets().len();
        app.init_resource::<Stage3dPhysicsShowcaseConfig>()
            .insert_resource(Stage3dShowcaseTelemetrySummary {
                registered_preset_count: preset_count,
                all_finite: true,
                all_spoiler_safe: true,
                ..Stage3dShowcaseTelemetrySummary::default()
            })
            .insert_resource(Time::<Fixed>::from_seconds(1.0 / STAGE3D_PHYSICS_FIXED_HZ))
            .configure_sets(
                FixedUpdate,
                (
                    Stage3dPhysicsSystemSet::StepHairContact,
                    Stage3dPhysicsSystemSet::StepClothAndJiggle,
                    Stage3dPhysicsSystemSet::CoupleWetCloth,
                    Stage3dPhysicsSystemSet::UpdateTelemetry,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                step_stage3d_actors_system.in_set(Stage3dPhysicsSystemSet::StepClothAndJiggle),
            )
            .add_systems(
                FixedUpdate,
                refresh_showcase_summary_system.in_set(Stage3dPhysicsSystemSet::UpdateTelemetry),
            );
    }
}

fn step_stage3d_actors_system(
    config: Res<Stage3dPhysicsShowcaseConfig>,
    mut actors: Query<(&mut Stage3dPmxActorBinding, &mut Stage3dActorTelemetry)>,
) {
    for (mut binding, mut telemetry) in &mut actors {
        *telemetry = binding.step_fixed(&config);
    }
}

fn refresh_showcase_summary_system(
    mut summary: ResMut<Stage3dShowcaseTelemetrySummary>,
    telemetries: Query<&Stage3dActorTelemetry>,
) {
    let mut actor_count = 0usize;
    let mut all_finite = true;
    let mut all_spoiler_safe = true;
    let mut max_hair_pen = 0.0_f32;
    let mut max_cloth_pen = 0.0_f32;
    let mut peak_pressure = 0.0_f32;
    let mut max_abyssal_layers = 0u32;
    let mut max_wet = 0.0_f32;

    for tel in &telemetries {
        actor_count += 1;
        all_finite &= tel.all_finite;
        all_spoiler_safe &= tel.spoiler_safe;
        max_hair_pen = max_hair_pen.max(tel.max_hair_penetration_m);
        max_cloth_pen = max_cloth_pen.max(tel.max_cloth_penetration_m);
        peak_pressure = peak_pressure.max(tel.peak_skindentation_pressure);
        max_abyssal_layers = max_abyssal_layers.max(tel.abyssal_layer_count);
        max_wet = max_wet.max(tel.max_wetness);
    }

    summary.ticks = summary.ticks.saturating_add(1);
    summary.actor_count = actor_count;
    summary.all_finite = all_finite;
    summary.all_spoiler_safe = all_spoiler_safe;
    summary.max_hair_penetration_m = max_hair_pen;
    summary.max_cloth_penetration_m = max_cloth_pen;
    summary.peak_skindentation_pressure = peak_pressure.clamp(0.0, 1.0);
    summary.max_abyssal_layer_count = max_abyssal_layers;
    summary.max_wetness = max_wet.clamp(0.0, 1.0);
}

fn ensure_spoiler_safe(actor_id: &str, display_name: &str) -> Result<(), Stage3dPmxError> {
    if !is_stage_text_spoiler_safe_ascii(actor_id)
        || !is_stage_text_spoiler_safe_ascii(display_name)
    {
        return Err(Stage3dPmxError::SpoilerFirewall {
            actor_id: actor_id.to_owned(),
            reason: "actor identifier or display name failed early-volume Spoiler Firewall"
                .to_owned(),
        });
    }
    Ok(())
}

fn find_head_bone_index(blueprint: &BevyRigBlueprint) -> usize {
    for bone in &blueprint.skeleton.bones {
        let lower = format!("{} {}", bone.name, bone.name_en).to_ascii_lowercase();
        if lower.contains("head") || bone.name == "\u{982d}" {
            return bone.index;
        }
    }
    0
}

fn build_hosiery_descriptor(
    actor_id: &str,
    preset: Option<&CharacterMaterialPreset>,
    solari_live: bool,
    wet_cloth: bool,
) -> Result<
    (
        Option<Stage3dHosieryShaderDescriptor>,
        Option<HosieryMaterialExtension>,
    ),
    Stage3dPmxError,
> {
    let Some(preset) = preset else {
        return Ok((None, None));
    };
    let Some(profile) = preset.primary_hosiery else {
        return Ok((None, None));
    };
    let skindent = preset.skindentation.unwrap_or(SkindentationParams {
        contact_pressure: 0.0,
        ..SkindentationParams::default()
    });
    let extension = HosieryMaterialExtension::try_new(&profile, &skindent).map_err(|err| {
        Stage3dPmxError::Shader {
            actor_id: actor_id.to_owned(),
            message: err.to_string(),
        }
    })?;
    let sample = evaluate_skindentation_profile(
        skindent.strap_center_v,
        &skindent,
        profile.skin_color,
        profile.sss_blood_tint,
    );
    let flags = HosieryFeatureFlags {
        solari_live,
        skindentation_displace: skindent.contact_pressure > 0.0,
        wet_cloth,
    };
    Ok((
        Some(Stage3dHosieryShaderDescriptor {
            shader_asset_path: HOSIERY_SHADER_ASSET_PATH.to_owned(),
            feature_flags: flags,
            optical_profile: profile,
            skindentation: skindent,
            center_displacement_norm: sample.displacement,
            wetness_diffuse_scale: 1.0,
        }),
        Some(extension),
    ))
}

fn build_abyssal_descriptor(
    actor_id: &str,
    preset: Option<&CharacterMaterialPreset>,
    solari_live: bool,
    reduced_motion: bool,
) -> Result<
    (
        Option<Stage3dAbyssalShaderDescriptor>,
        Option<AbyssalVoidMaterialExtension>,
    ),
    Stage3dPmxError,
> {
    let Some(preset) = preset else {
        return Ok((None, None));
    };
    let Some(params) = preset.abyssal_void else {
        return Ok((None, None));
    };
    let extension =
        AbyssalVoidMaterialExtension::try_new(&params).map_err(|err| Stage3dPmxError::Shader {
            actor_id: actor_id.to_owned(),
            message: err.to_string(),
        })?;
    let sample = evaluate_abyssal_layer_sample(
        [0.42, 0.58],
        [0.18, -0.12, 0.97],
        params.layer_count.saturating_sub(1),
        0.0,
        &params,
        reduced_motion,
    );
    let flags = AbyssalFeatureFlags {
        solari_live,
        reduced_motion,
    };
    Ok((
        Some(Stage3dAbyssalShaderDescriptor {
            shader_asset_path: ABYSSAL_SHADER_ASSET_PATH.to_owned(),
            feature_flags: flags,
            params,
            deepest_nebula_density: sample.nebula_density,
            deepest_star_intensity: sample.star_intensity,
        }),
        Some(extension),
    ))
}

fn build_actor_cloth_and_obstacles(
    actor_id: &str,
    garter_rigs: &[GarterStrapRig],
    thigh_capsules: &[ThighCapsuleProxy],
) -> Result<(AvbdClothMesh, Vec<OgcObstacle>, Vec<WetClothEdge>), Stage3dPmxError> {
    if let (Some(rig), Some(capsule)) = (garter_rigs.first(), thigh_capsules.first()) {
        // Wrap a cylindrical thigh cloth sleeve around the garter capsule so
        // skindentation pressure and flanking bulge evaluate continuously.
        let cols = 12usize;
        let rows = 5usize;
        let target_t = rig
            .control_points
            .first()
            .map_or(0.35, |cp| cp.axial_t)
            .clamp(0.18, 0.82);
        let t_min = (target_t - 0.14).max(0.02);
        let t_max = (target_t + 0.14).min(0.98);
        let radial_clearance = 0.002;
        let mut positions = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            let v = r as f32 / (rows - 1) as f32;
            let axial_t = t_min + (t_max - t_min) * v;
            for c in 0..cols {
                let angle = (c as f32 / cols as f32) * std::f32::consts::TAU;
                positions.push(capsule.surface_point(axial_t, angle, radial_clearance));
            }
        }
        let mut solver = AvbdSolver::new(positions, 0.015, AvbdParams::default()).map_err(|e| {
            Stage3dPmxError::Cloth {
                actor_id: actor_id.to_owned(),
                message: e.to_string(),
            }
        })?;
        let idx = |c: usize, r: usize| r * cols + (c % cols);
        let mut triangles = Vec::with_capacity(cols * (rows - 1) * 2);
        let mut edges = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                let a = idx(c, r);
                let b = idx(c + 1, r);
                let rest = solver.positions[a].distance(solver.positions[b]);
                solver
                    .push_distance_constraint(DistanceConstraint::cloth_stretch(a, b, rest, 450.0));
                edges.push(WetClothEdge { a, b });
                if r + 1 < rows {
                    let d = idx(c, r + 1);
                    let rest_v = solver.positions[a].distance(solver.positions[d]);
                    solver.push_distance_constraint(DistanceConstraint::cloth_stretch(
                        a, d, rest_v, 450.0,
                    ));
                    edges.push(WetClothEdge { a, b: d });
                    let b_next = idx(c + 1, r + 1);
                    triangles.push([a, b, b_next]);
                    triangles.push([a, b_next, d]);
                }
            }
        }
        // Pin top and bottom sleeve hems lightly so the stocking band stays positioned
        // across the garter zone under gravity.
        for c in 0..cols {
            let top = idx(c, 0);
            let bot = idx(c, rows - 1);
            solver.push_pin_constraint(PinConstraint::hard_pin(top, solver.positions[top]));
            solver.push_pin_constraint(PinConstraint::hard_pin(bot, solver.positions[bot]));
        }
        solver
            .rebuild_topology()
            .map_err(|e| Stage3dPmxError::Cloth {
                actor_id: actor_id.to_owned(),
                message: e.to_string(),
            })?;
        let obstacle = OgcObstacle::Capsule {
            id: capsule.entity_id,
            a: capsule.a,
            b: capsule.b,
            radius: capsule.radius,
            offset: 0.001,
            layer: 0,
            friction: 0.35,
        };
        return Ok((AvbdClothMesh::new(solver, triangles), vec![obstacle], edges));
    }

    // Standard hanging skirt/cape cloth panel with a torso capsule obstacle behind it.
    let spec = ClothPanelSpec {
        cols: 4,
        rows: 4,
        spacing: 0.06,
        origin: Vec3::new(-0.09, 0.95, 0.14),
        vertex_mass: 0.025,
        stretch_stiffness: 600.0,
        bend_stiffness: 18.0,
    };
    let (mut solver, triangles) =
        AvbdSolver::grid_panel(spec, AvbdParams::default()).map_err(|e| {
            Stage3dPmxError::Cloth {
                actor_id: actor_id.to_owned(),
                message: e.to_string(),
            }
        })?;
    for c in 0..spec.cols {
        solver.push_pin_constraint(PinConstraint::hard_pin(c, solver.positions[c]));
    }
    solver
        .rebuild_topology()
        .map_err(|e| Stage3dPmxError::Cloth {
            actor_id: actor_id.to_owned(),
            message: e.to_string(),
        })?;
    let mut edges = Vec::new();
    for dc in &solver.distance_constraints {
        edges.push(WetClothEdge { a: dc.a, b: dc.b });
    }
    let obstacle = OgcObstacle::Capsule {
        id: 1,
        a: Vec3::new(0.0, 0.96, 0.0),
        b: Vec3::new(0.0, 0.62, 0.0),
        radius: 0.11,
        offset: 0.002,
        layer: 0,
        friction: 0.35,
    };
    Ok((AvbdClothMesh::new(solver, triangles), vec![obstacle], edges))
}

fn build_vertex_proxies(cloth: &AvbdClothMesh) -> Vec<ClothVertexProxy> {
    cloth
        .solver
        .positions
        .iter()
        .zip(cloth.solver.velocities.iter())
        .zip(cloth.solver.masses.iter())
        .map(|((pos, vel), mass)| ClothVertexProxy {
            position: pos.to_array(),
            velocity: vel.to_array(),
            dry_mass: (*mass).max(0.001),
            normal: [0.0, 0.0, 1.0],
        })
        .collect()
}

struct MoistureParticleBatch {
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    masses: Vec<f32>,
    is_snow: bool,
}

fn synthesize_moisture_particles(
    mode: WetExposureMode,
    proxies: &[ClothVertexProxy],
) -> MoistureParticleBatch {
    match mode {
        WetExposureMode::Dry => MoistureParticleBatch {
            positions: Vec::new(),
            velocities: Vec::new(),
            masses: Vec::new(),
            is_snow: false,
        },
        WetExposureMode::RainMist => {
            let mut positions = Vec::with_capacity(proxies.len());
            let mut velocities = Vec::with_capacity(proxies.len());
            let mut masses = Vec::with_capacity(proxies.len());
            for p in proxies.iter().step_by(2) {
                positions.push([p.position[0], p.position[1] + 0.02, p.position[2] + 0.01]);
                velocities.push([0.0, -1.8, -0.15]);
                masses.push(0.005);
            }
            MoistureParticleBatch {
                positions,
                velocities,
                masses,
                is_snow: false,
            }
        }
        WetExposureMode::SnowDrift => {
            let mut positions = Vec::with_capacity(proxies.len());
            let mut velocities = Vec::with_capacity(proxies.len());
            let mut masses = Vec::with_capacity(proxies.len());
            for p in proxies.iter().step_by(2) {
                positions.push([p.position[0], p.position[1] + 0.025, p.position[2] + 0.015]);
                velocities.push([0.1, -0.65, -0.05]);
                masses.push(0.004);
            }
            MoistureParticleBatch {
                positions,
                velocities,
                masses,
                is_snow: true,
            }
        }
    }
}

fn summarize_wetness(buffer: &ClothWetnessBuffer) -> (f32, f32, f32, bool) {
    if buffer.wetness.is_empty() {
        return (0.0, 0.0, 0.0, true);
    }
    let mut min_w = f32::INFINITY;
    let mut max_w = f32::NEG_INFINITY;
    let mut sum = 0.0_f32;
    let mut all_finite = true;
    for &w in &buffer.wetness {
        all_finite &= w.is_finite();
        let clamped = w.clamp(0.0, 1.0);
        min_w = min_w.min(clamped);
        max_w = max_w.max(clamped);
        sum += clamped;
    }
    let mean_w = (sum / buffer.wetness.len() as f32).clamp(0.0, 1.0);
    (
        min_w.clamp(0.0, 1.0),
        mean_w,
        max_w.clamp(0.0, 1.0),
        all_finite,
    )
}

fn compute_max_hair_penetration(solver: &HairContactSolver) -> f32 {
    let mut max_pen = 0.0_f32;
    for strand in solver.strands() {
        let gap_opt = match strand.support {
            HairSupportZoneKind::Back => {
                let rear_depth = solver.rear_grid().depth(strand.root);
                if rear_depth.is_finite() {
                    Some(-strand.root[2] - rear_depth)
                } else {
                    None
                }
            }
            _ => solver.exact_torso_gap(strand.root),
        };
        if let Some(gap) = gap_opt
            && gap < -PENETRATION_EPSILON_M
        {
            max_pen = max_pen.max(-gap);
        }
    }
    max_pen
}

fn compute_max_cloth_penetration(positions: &[Vec3], obstacles: &[OgcObstacle]) -> f32 {
    let mut max_pen = 0.0_f32;
    for &pos in positions {
        for obstacle in obstacles {
            if let Some(contact) = obstacle.query_point(pos, 0.0)
                && contact.signed_distance < -PENETRATION_EPSILON_M
            {
                max_pen = max_pen.max(-contact.signed_distance);
            }
        }
    }
    max_pen
}

fn build_synthetic_rig_blueprint(member: Stage3dShowcaseCastMember) -> BevyRigBlueprint {
    let mut mat_tags = vec![SemanticTag::SkirtCloth];
    let mut abyssal_void_materials = Vec::new();
    if member
        .preset_id()
        .is_some_and(|id| preset_for(id).primary_hosiery.is_some())
    {
        mat_tags.push(SemanticTag::HosieryStockings);
    }
    if member
        .preset_id()
        .is_some_and(|id| preset_for(id).abyssal_void.is_some())
    {
        mat_tags.push(SemanticTag::AbyssalVoid);
        abyssal_void_materials.push(0);
    }

    let bones = vec![
        BoneBlueprint {
            index: 0,
            name: "\u{4e0a}\u{534a}\u{8eab}2".to_owned(),
            name_en: "upper_body_chest".to_owned(),
            parent: None,
            bind_translation: [0.0, 1.25, 0.0],
            inverse_bindpose: MAT4_IDENTITY,
            tags: vec![SemanticTag::StandardBody],
        },
        BoneBlueprint {
            index: 1,
            name: "\u{982d}".to_owned(),
            name_en: "head".to_owned(),
            parent: Some(0),
            bind_translation: [0.0, 1.48, 0.0],
            inverse_bindpose: MAT4_IDENTITY,
            tags: vec![SemanticTag::StandardBody],
        },
        BoneBlueprint {
            index: 2,
            name: "\u{5f8c}\u{9aea}1".to_owned(),
            name_en: "hair_back_01".to_owned(),
            parent: Some(1),
            bind_translation: [0.0, 1.42, -0.09],
            inverse_bindpose: MAT4_IDENTITY,
            tags: vec![SemanticTag::HairChain],
        },
        BoneBlueprint {
            index: 3,
            name: "\u{5f8c}\u{9aea}2".to_owned(),
            name_en: "hair_back_02".to_owned(),
            parent: Some(2),
            bind_translation: [0.0, 1.28, -0.10],
            inverse_bindpose: MAT4_IDENTITY,
            tags: vec![SemanticTag::HairChain],
        },
    ];

    let positions = vec![[-0.12, 0.0, 0.0], [0.12, 0.0, 0.0], [0.0, 1.65, 0.0]];
    let submeshes = vec![SubmeshSlot {
        material_index: 0,
        name: format!("{}_primary", member.actor_id()),
        name_en: format!("{}_primary", member.actor_id()),
        index_start: 0,
        index_count: 3,
        texture_path: None,
        sphere_texture_path: None,
        sphere_mode: SphereMode::Disabled,
        double_sided: true,
        alpha_cutout_hint: false,
        tags: mat_tags,
    }];

    BevyRigBlueprint {
        model_name: member.display_name().to_owned(),
        model_name_en: member.display_name().to_owned(),
        source_version: 2.0,
        coordinate_space: CoordinateSpace::BevyRightHanded,
        mesh: SkinnedMeshBlueprint {
            positions,
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]],
            additional_uvs: Vec::new(),
            indices: vec![0, 1, 2],
            joint_indices: vec![[0, 0, 0, 0]; 3],
            joint_weights: vec![[1.0, 0.0, 0.0, 0.0]; 3],
            sdef_params: Vec::new(),
            submeshes,
        },
        skeleton: SkeletonBlueprint { bones },
        physics: AvianPhysicsBlueprint {
            colliders: vec![AvianColliderBlueprint {
                rigid_body_index: 0,
                name: "torso_proxy".to_owned(),
                name_en: "torso_proxy".to_owned(),
                bone_index: Some(0),
                group: 0,
                non_collision_mask: 0,
                shape: ColliderShapeBlueprint::Capsule {
                    radius: 0.11,
                    half_height: 0.17,
                },
                position: [0.0, 1.24, 0.0],
                rotation_euler: [0.0, 0.0, 0.0],
                mass: 0.0,
                linear_damping: 0.0,
                angular_damping: 0.0,
                restitution: 0.0,
                friction: 0.35,
                mode: RigidBodyMode::Static,
                tags: vec![SemanticTag::StandardBody],
            }],
            joints: Vec::new(),
        },
        extraction: RigPhysicsExtraction {
            materials: Vec::new(),
            bones: Vec::new(),
            rigid_bodies: Vec::new(),
            collider_proxies: Vec::new(),
            spring_chains: Vec::new(),
            garter_straps: Vec::new(),
            jiggle_groups: vec![JiggleBoneGroup {
                name: format!("{}_secondary", member.actor_id()),
                side: JiggleSide::Center,
                bone_indices: vec![2, 3],
                rigid_body_indices: Vec::new(),
            }],
            skindentation_zones: Vec::new(),
            face_stencil_materials: Vec::new(),
            eye_highlight_materials: Vec::new(),
            abyssal_void_materials,
        },
    }
}
