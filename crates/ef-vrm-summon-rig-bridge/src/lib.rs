//! VRM summon rig, spring-bone, and hosiery/foil material bridge connecting Stage3D
//! characters to Bevy 0.20 tabletop cards.

#![forbid(unsafe_code)]

pub mod error;
pub mod material;
pub mod report;
pub mod rig;
pub mod timeline;

pub use error::{Result, VrmSummonError};
pub use material::{
    CardFoilMaterialEntry, FoilFinish, HosieryMaterialEntry, HosieryMaterialEvaluation,
    MAX_ALPHA_CUTOFF, MAX_ANISO_ROUGHNESS, MAX_DENIER, MAX_IOR, MIN_ALPHA_CUTOFF,
    MIN_ANISO_ROUGHNESS, MIN_DENIER, MIN_IOR, RayRule, SummonMaterialTable,
    clamp_anisotropic_roughness, default_summon_material_table, evaluate_hosiery_material,
    validate_card_foil_entry, validate_hosiery_entry, validate_material_table,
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
