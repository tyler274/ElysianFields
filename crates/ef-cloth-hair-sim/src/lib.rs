#![forbid(unsafe_code)]
//! Headless deterministic 120 Hz XPBD Cosserat hair, panel garment cloth,
//! and strain-coupled stockings/fishnets optical simulation crate.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod cloth;
pub mod hair;
pub mod hosiery;
pub mod hosiery_and_ipc_stability_bounds;
pub mod memory;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    ClothHairAnchorEntity, ClothHairSimPlugin, ClothHairSimResource, ClothHairTickStats,
    ClothHairWindEvent,
};
pub use cloth::{
    ClothEdgeConstraint, ClothSolver, ClothVertex, GarmentPanel, compute_triangle_area_stretch,
};
pub use hair::{
    BodyCapsule, FIXED_DT, HairNode, HairSolver, HairStrand, HairSupportZone, MAX_SUBSTEPS,
};
pub use hosiery::{
    FishnetSample, HOSIERY_WGSL_SHADER, HosieryOpticalParams, HosieryPreset, HosierySample,
    PatternKind, evaluate_fishnet_coverage, evaluate_hosiery_transmittance,
    validate_hosiery_shader,
};
pub use hosiery_and_ipc_stability_bounds::{
    DENIER_MAX, DENIER_MIN, GARTER_MAX_EDGE_BULGE_UM, GARTER_MAX_SKINDENT_UM,
    GARTER_MAX_STRAIN_BPS, GARTER_MAX_STRETCH_BPS, GarterSeamEval, HOSIERY_BPS_MAX,
    HOSIERY_IPC_KANI_HARNESS_COUNT, IPC_MAX_BARRIER_ENERGY_BPS, IPC_MAX_DHAT_UM, IPC_MAX_OFFSET_UM,
    IPC_MIN_DHAT_UM, IpcBarrierError, IpcBarrierParams, IpcClearanceState, clamp_denier,
    clamp_garter_strain_bps, clamp_garter_stretch_bps, clamp_ipc_dhat_um,
    compute_ipc_barrier_energy_bps, evaluate_denier_base_opacity_bps,
    evaluate_denier_opacity_with_grazing_bps, evaluate_garter_seam, evaluate_ipc_clearance,
    validate_ipc_barrier_params,
};
pub use memory::{SimError, SimulationArenaBudget};
