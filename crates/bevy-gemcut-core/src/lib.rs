#![forbid(unsafe_code)]
//! Clean-room pure-Rust gemcutting CAD core.
//!
//! Provides:
//! - GemCAD `.asc` parser and serializer
//! - Bounds-checked binary `.gem` reader and writer
//! - Minimal pure-Rust Gem Cut Studio `.gcs` XML reader and writer
//! - 3D half-space Sutherland-Hodgman polyhedron solver with symmetry expansion
//! - Meetpoint solver and tangent-ratio refractive-index angle scaler
//! - Cylindrical concave mandrel carving and tessellation helper
//! - Wavefront `.obj` and ASCII/binary `.stl` mesh exporters
//! - Twelve mineral optical profiles with Cauchy dispersion and Beer-Lambert absorption
//! - Deterministic CPU spectral raytracer (ISO, COS, Fire, Scintillation, Windowing)
//! - Deterministic merit-function crown/pavilion angle optimizer
//! - Twelve built-in procedural reference cuts
//! - Intaglio, reverse-intaglio, and Essex crystal relief carving & raytracing
//! - Eight bounded zero-escape Kani formal-verification harnesses

pub mod concave;
pub mod export;
pub mod formal_proofs;
pub mod format;
pub mod gemcad_optics_and_intaglio_relief_bounds;
pub mod geometry;
pub mod intaglio;
pub mod meetpoint;
pub mod optics;
pub mod optimizer;
pub mod presets;

pub use concave::{
    MandrelCut, mandrel_for_pavilion_facet, subtract_mandrel_from_mesh, tessellate_mandrel_cap,
};
pub use export::{export_obj, export_stl_ascii, export_stl_binary};
pub use formal_proofs::GEMCUT_KANI_HARNESS_COUNT;
pub use format::{
    FacetTier, GemDesign, GemFormatError, SymmetrySpec, parse_asc, parse_gcs, parse_gem_binary,
    serialize_asc, serialize_gcs, serialize_gem_binary,
};
pub use gemcad_optics_and_intaglio_relief_bounds::{
    ALLOWED_INDEX_GEARS, GEMCAD_OPTICS_KANI_HARNESS_COUNT, GemcadOpticsBoundsError,
    GemcadOpticsInput, GemcadOpticsReport, MAX_CRITICAL_ANGLE_MDEG, MAX_DISPERSION_MILLI,
    MAX_RELIEF_DEPTH_UM, MAX_RI_MILLI, MIN_RI_MILLI, MIN_STRUCTURAL_WALL_UM, OPTICS_SCORE_MAX_BPS,
    compute_optical_ascendancy_bps_pure, dispersion_fire_bps_pure, evaluate_gemcad_intaglio_optics,
    expand_symmetry_steps, intaglio_mode_bonus_bps, is_valid_index_gear_pure,
    is_valid_symmetry_fold_pure, snell_critical_angle_mdeg_pure, validate_asc_index_and_symmetry,
};
pub use geometry::{
    FacetPlane, GemFace, GemGeometryError, GemMesh, GemMetrics, GemVec3Ext, Vec3, build_gem_mesh,
    build_half_spaces, expand_symmetry_indices, facet_normal,
};
pub use intaglio::{
    CarvingFinish, IntaglioMode, IntaglioRayConfig, IntaglioRaySample, MAX_INTAGLIO_MARCH_STEPS,
    MAX_RELIEF_DIM, MIN_INTAGLIO_MARCH_STEPS, ReliefArchetype, ReliefError, ReliefHeightfield,
    procedural_silhouette_relief, trace_intaglio_ray,
};
pub use meetpoint::{
    realign_tier_to_meetpoint, rescale_design_for_ri, solve_meetpoint_distance,
    solve_three_plane_vertex, tangent_ratio_scale_angle,
};
pub use optics::{
    FRAUNHOFER_C_UM, FRAUNHOFER_D_UM, FRAUNHOFER_F_UM, MineralKind, MineralProfile, OpticalMetrics,
    RaytraceConfig, beer_lambert_transmittance, critical_angle_rad, fresnel_unpolarized,
    mineral_profiles, trace_gem_optics,
};
pub use optimizer::{
    MeritWeights, OptimizationConfig, OptimizationResult, compute_merit_score,
    optimize_crown_pavilion_angles,
};
pub use presets::PresetCut;
