#![forbid(unsafe_code)]
//! Clean-room pure-Rust hair geometry-to-groom converter inspired by
//! volumetric hair-card extraction and multi-plane strand atlas packing.
//!
//! Provides:
//! - Explicit scalp ellipsoid and BVH-accelerated proxy mesh clearance queries
//! - Continuous 3D scalp orientation/flow field (partings, whorls, bangs,
//!   temple pockets, braid-wall seams, and multi-ponytail gather collars)
//! - Macro C2-continuous natural cubic spline master guides (`580..=605`,
//!   default `592`) and deterministic child clumps/curls/flyaways
//! - XPBD/AVBD simulation binding attributes (`xpbd_bind_u`,
//!   `xpbd_surface_hold`, `tie_group_id`)
//! - Multi-LOD hair-card strips (`Lod0 >= Lod1 >= Lod2` triangles)
//! - Pure-Rust procedural RGBA8 multi-plane atlas baker (`albedo_alpha`,
//!   `normal_flow`, `strand_data`) with zero external image dependencies
//! - Deterministic Wavefront `.obj` card export and JSON manifest serialization
//! - Five bounded zero-escape Kani formal-verification harnesses

pub mod cards;
pub mod export;
pub mod flow_field;
pub mod formal_proofs;
pub mod guides;
pub mod math;
pub mod scalp;
pub mod strand_stability_and_budget;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use cards::{
    CardError, HairAtlasBuffers, HairAtlasConfig, HairCardConfig, HairCardLodSet, HairCardMesh,
    HairCardVertex, LodTier, MAX_STRANDS_PER_COLUMN, RgbaImage, bake_procedural_atlas,
    generate_hair_card_lods,
};
pub use export::{
    AtlasManifestEntry, ExportError, GroomManifest, LodManifestEntry, build_groom_manifest,
    export_cards_obj, export_groom_manifest_json,
};
pub use flow_field::{
    BangsZone, BraidWallSeam, FlowEval, HairFlowField, PartingLine, PonytailCollar, TemplePocket,
    Whorl,
};
pub use formal_proofs::ANY_HAIR_KANI_HARNESS_COUNT;
pub use guides::{
    ChildStrand, DEFAULT_MASTER_GUIDE_COUNT, GroomStrands, GuideConfig, GuideError,
    MAX_CHILDREN_PER_GUIDE, MAX_CONTROL_KNOT_COUNT, MAX_MASTER_GUIDE_COUNT, MAX_POINTS_PER_GUIDE,
    MIN_MASTER_GUIDE_COUNT, MasterGuide, SolidHairMesh, compute_xpbd_bind_u,
    compute_xpbd_surface_hold, eval_catmull_rom, eval_natural_cubic_spline,
    generate_guides_and_children, max_curvature_step,
};
pub use math::{Aabb3, Rng64, Vec2, Vec3, Vec3Ext, clamp01, fnv1a_64, smoothstep};
pub use scalp::{
    ClearanceQuery, HairlineMask, ScalpBvhNode, ScalpEllipsoid, ScalpError, ScalpProxy,
    ScalpRootSample, sample_scalp_roots,
};
pub use strand_stability_and_budget::{
    COSERAT_STEP_US, COSERAT_TICK_HZ, CapsuleClearanceProjection, CapsuleSegmentUm,
    CosseratBudgetError, CosseratComplianceConfig, CosseratStrandBudgetConfig,
    DEFAULT_CAPSULE_CLEARANCE_UM, DEFAULT_LOD0_MAX_DIST_MM, DEFAULT_LOD1_MAX_DIST_MM,
    DEFAULT_LOD2_MAX_DIST_MM, DEFAULT_MASTER_GUIDE_BUDGET, DEFAULT_SEGMENTS_PER_STRAND,
    DEFAULT_STRETCH_RATIO_BPS, DEFAULT_SUBSTEPS_PER_TICK, HairLodBudget, HairParticleBudgetCheck,
    HairSimLodTier, LodDistanceThresholds, MAX_ALLOWED_STRETCH_BPS, MAX_CAPSULE_CLEARANCE_UM,
    MAX_CAPSULE_RADIUS_UM, MAX_COMPLIANCE_BPS, MAX_GLOBAL_STRAND_BUDGET, MAX_LOD_DISTANCE_MM,
    MAX_MASTER_GUIDE_BUDGET, MAX_PARTICLES_PER_GROOM, MAX_SEGMENTS_PER_STRAND,
    MAX_SUBSTEPS_PER_TICK, MIN_CAPSULE_CLEARANCE_UM, MIN_COMPLIANCE_BPS, MIN_MASTER_GUIDE_BUDGET,
    MIN_SEGMENTS_PER_STRAND, MIN_STRETCH_RATIO_BPS, MIN_SUBSTEPS_PER_TICK, Point3Um,
    STRAND_STABILITY_KANI_HARNESS_COUNT, cap_strands_for_particle_budget, clamp_capsule_radius_um,
    clamp_clearance_um, clamp_compliance_bps, clamp_stretch_ratio_bps, clamp_substeps,
    compute_particle_count, effective_stiffness_bps, enforce_radial_clearance_um,
    evaluate_capsule_clearance_3d_um, isqrt_u128, point_to_segment_distance_um, substep_dt_us,
};

/// Top-level error type returned by `build_hair_groom`.
#[derive(Debug, Error)]
pub enum AnyHairError {
    #[error(transparent)]
    Scalp(#[from] ScalpError),
    #[error(transparent)]
    Guide(#[from] GuideError),
    #[error(transparent)]
    Card(#[from] CardError),
    #[error(transparent)]
    Export(#[from] ExportError),
}

/// Complete end-to-end configuration for converting scalp/flow/volume inputs
/// into a volumetric groom, multi-LOD hair cards, and RGBA8 atlas maps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AnyHairConfig {
    pub hairline: HairlineMask,
    pub guides: GuideConfig,
    pub cards: HairCardConfig,
    pub atlas: HairAtlasConfig,
}

/// Complete pure-Rust hair groom bundle ready for simulation and export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnyHairGroom {
    pub config: AnyHairConfig,
    pub scalp: ScalpProxy,
    pub flow: HairFlowField,
    pub strands: GroomStrands,
    pub cards: HairCardLodSet,
    pub atlas: HairAtlasBuffers,
}

/// Runs the full offline geometry-to-groom pipeline end to end.
pub fn build_hair_groom(
    scalp: ScalpProxy,
    flow: HairFlowField,
    solid_mesh: Option<&SolidHairMesh>,
    config: AnyHairConfig,
) -> Result<AnyHairGroom, AnyHairError> {
    let strands =
        generate_guides_and_children(&scalp, &flow, config.hairline, solid_mesh, &config.guides)?;
    let cards = generate_hair_card_lods(&scalp, &strands.master_guides, &config.cards);
    let atlas = bake_procedural_atlas(&config.atlas)?;
    Ok(AnyHairGroom {
        config,
        scalp,
        flow,
        strands,
        cards,
        atlas,
    })
}
