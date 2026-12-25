//! Headless deterministic 120 Hz XPBD Cosserat hair, panel garment cloth,
//! and strain-coupled stockings/fishnets optical simulation crate.

pub mod cloth;
pub mod hair;
pub mod hosiery;
pub mod memory;

pub use cloth::{
    ClothEdgeConstraint, ClothSolver, ClothVertex, GarmentPanel, compute_triangle_area_stretch,
};
pub use hair::{BodyCapsule, FIXED_DT, HairNode, HairSolver, HairStrand, HairSupportZone};
pub use hosiery::{
    FishnetSample, HOSIERY_WGSL_SHADER, HosieryOpticalParams, HosieryPreset, HosierySample,
    PatternKind, evaluate_fishnet_coverage, evaluate_hosiery_transmittance,
    validate_hosiery_shader,
};
pub use memory::{SimError, SimulationArenaBudget};
