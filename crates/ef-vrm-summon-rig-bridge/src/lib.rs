//! VRM summon rig, spring-bone, and hosiery/foil material bridge connecting Stage3D
//! characters to Bevy 0.20 tabletop cards.

#![forbid(unsafe_code)]

pub mod any_hair_bridge;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod bone_index_and_spring_chain_bounds;
pub mod error;
pub mod live_material_bridge;
pub mod material;
pub mod pmx_hair_contact;
pub mod report;
pub mod rig;
pub mod timeline;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    PmxHairContactComponent, PmxHairContactMetricsResource, PmxHairContactSystemSet,
    RegisterVrmSummonBindingMessage, SpawnVrmSummonPlanMessage, VrmSummonEntityComponent,
    VrmSummonMaterialTableResource, VrmSummonRigBevyPlugin, VrmSummonRigRegistry,
    VrmSummonRigSystemSet, VrmSummonTimelineEventMessage, binding_to_bevy_transform,
    default_vrm_gltf_scene_label,
};
pub use bone_index_and_spring_chain_bounds::{
    DEFAULT_ACTIVE_RIG_CAP, MAX_ACTIVE_RIG_CAP, MAX_CHAIN_NODES_BOUND, MAX_RIG_BONES,
    MAX_TOTAL_NODES_BOUND, MIN_ACTIVE_RIG_CAP, RigCapReservation, SPRING_DAMPING_BPS_SCALE,
    VrmRigBoundError, apply_spring_damping_velocity_pure, clamp_active_rig_cap_pure,
    clamp_spring_damping_bps_pure, release_active_rigs_bounded_pure,
    reserve_active_rigs_bounded_pure, validate_spring_chain_node_count_pure,
    validate_vrm_bone_index_pure,
};

pub use any_hair_bridge::{
    AvbdHairBendConstraint, AvbdHairConstraintSet, AvbdHairDistanceConstraint,
    AvbdHairDistanceKind, AvbdHairPinConstraint, AvbdHairVertexBinding,
    CLEARANCE_VERIFY_TOLERANCE_M, DEFAULT_AVBD_BEND_STIFFNESS,
    DEFAULT_AVBD_COLLAR_TETHER_STIFFNESS, DEFAULT_AVBD_ROOT_PIN_STIFFNESS,
    DEFAULT_AVBD_STRETCH_STIFFNESS, DEFAULT_HEAD_ORIGIN_M, DEFAULT_LINKS_PER_CHAIN,
    DEFAULT_MAX_GUIDE_CHAINS, DEFAULT_NECK_RADIUS_M, DEFAULT_SHOULDER_RADIUS_M,
    DEFAULT_SKULL_RADIUS_M, DEFAULT_SOFT_PIN_THRESHOLD, HairGroomBridgeConfig,
    HairGroomPhysicsBinding, HairSwaySimulationReport, MAX_ROOT_PIN_DRIFT_M, PmxHairScalpFlow,
    ROOT_PIN_BIND_U_EPS, default_shoulder_torso_triangles, pmx_blueprint_to_scalp_and_flow,
};
pub use error::{Result, VrmSummonError};
pub use live_material_bridge::{
    SUMMON_MAX_DISPERSION, SUMMON_MAX_HDR_EMISSIVE, SUMMON_MAX_INTAGLIO_RELIEF_UM,
    SummonLiveMaterialDescriptor, SummonLiveMaterialRequest, build_summon_live_material_descriptor,
    build_summon_live_material_from_foil, build_summon_live_material_from_hosiery,
};
pub use material::{
    CardFoilMaterialEntry, FoilFinish, HosieryMaterialEntry, HosieryMaterialEvaluation,
    MAX_ALPHA_CUTOFF, MAX_ANISO_ROUGHNESS, MAX_DENIER, MAX_IOR, MIN_ALPHA_CUTOFF,
    MIN_ANISO_ROUGHNESS, MIN_DENIER, MIN_IOR, RayRule, SummonMaterialTable,
    clamp_anisotropic_roughness, default_summon_material_table, evaluate_hosiery_material,
    validate_card_foil_entry, validate_hosiery_entry, validate_material_table,
};
pub use pmx_hair_contact::{
    GAP_AUDIT_MAX_CONSECUTIVE_ROWS, GAP_AUDIT_THRESHOLD_PX, GarmentDepthGrid, HAIR_GAP_RESET_MS,
    HAIR_GRID_BOTTOM_Y_M, HAIR_GRID_CELL_M, HAIR_GRID_COLUMNS, HAIR_GRID_HEIGHT, HAIR_GRID_ROWS,
    HAIR_GRID_TILE_SIZE, HAIR_GRID_WIDTH, HAIR_SOLVER_DT, HAIR_SOLVER_HZ, HAIR_SOLVER_STEP_MS,
    HairContactSolver, HairSkinSample, HairStrandSpec, HairSupportZoneKind, HelperStripReason,
    LOWER_CASCADE_COLLAR_HEIGHT_M, LOWER_CASCADE_MAX_HEAD_BLEND, MAT4_IDENTITY, Mat4Cols,
    PmxHairChainBinding, PmxMaterialBinding, PmxPhysicsBinding, PmxSummonRigDescriptor,
    PmxSummonRigOptions, REAR_TIP_MAX_FRAME_SPEED_60HZ_M, RigAttachmentMetrics,
    SETTLE_STATIC_TOLERANCE_M, SHOULDER_EDGE_SLOPE_MM_PER_MM, SilhouetteGapAuditConfig,
    SilhouetteGapAuditReport, StrippedSubmeshSlot, audit_silhouette_gap, is_helper_submesh_slot,
    mat4_from_quat_translation, mat4_transform_point, mat4_transform_vector,
    pmx_blueprint_to_summon_rig, quat_from_euler_yxz,
};
pub use report::{
    MaterialShowcaseSummary, SHOWCASE_SEED, VrmSummonRigReport, run_vrm_summon_rig_showcase,
    run_vrm_summon_rig_showcase_json, try_run_vrm_summon_rig_showcase,
};
pub use rig::{
    CARD_ANCHOR_HEIGHT_M, CARD_ANCHOR_WIDTH_M, CardToTabletopTransform,
    MAX_SPRING_BONE_CHAIN_NODES, MAX_SUMMON_SCALE, MAX_TOTAL_SPRING_BONE_NODES, MIN_SUMMON_SCALE,
    SpringBoneChain, SpringBoneNode, StageSlot, SummonCardAnchor, TABLETOP_HALF_EXTENT_X,
    TABLETOP_HALF_EXTENT_Z, TABLETOP_MAX_Y, TABLETOP_MIN_Y, VrmSummonBinding, binding_proportions,
    build_default_summon_binding, clamp_summon_scale, compute_spawn_transform, enforce_skip_pace,
    export_binding_capsules, preview_spring_bone_hair_sim, resolve_entry_duration_ms,
    validate_binding, validate_spring_bone_chain,
};
pub use timeline::{
    SummonBeatDescriptor, SummonBeatKind, SummonChoreographyPlan, SummonTimelineEvent,
    build_summon_choreography_plan, step_summon_choreography, validate_summon_choreography_plan,
};
