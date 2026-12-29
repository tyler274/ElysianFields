#![forbid(unsafe_code)]
//! Standalone, deterministic cloth, contact, strap-rigging, and soft-tissue
//! dynamics crate for Bevy `0.20.1` and `avian3d 0.8.0`.
//!
//! # Algorithms
//! - **AVBD** ([`avbd`]): Augmented Vertex Block Descent (Giles, Diaz & Yuksel,
//!   SIGGRAPH 2025) building on Vertex Block Descent (Chen et al., SIGGRAPH 2024)
//!   with dual multipliers, adaptive penalty ramps, warm-starting, and
//!   deterministic graph coloring.
//! - **OGC** ([`ogc`]): Offset Geometric Contact (Chen et al., SIGGRAPH 2025)
//!   with volumetric face/primitive offsetting, per-vertex local displacement
//!   bounds, orthogonal contact forces, and penetration-free projection.
//! - **Strap Rigging & Skindentation** ([`garter_strap`]): Parametric loop/spline
//!   strap rigging coupled to capsule limb proxies producing continuous
//!   [`SkindentationContactBuffer`] outputs ready for hosiery shading.
//! - **Soft-Tissue Jiggle** ([`jiggle`]): Unconditionally energy-decaying
//!   120 Hz damped spring chains, volume-preserving soft-tissue cages,
//!   stretch/angular clamps, timestamp-gap resets, and engine-neutral 6-DOF
//!   spring joint descriptors.
//! - **Bevy + Avian Plugin** ([`plugin`]): [`AvianAvbdClothPlugin`] integrating
//!   ECS components, `avian3d` collider syncing, and deterministic GPU compute
//!   dispatch plans ([`AvbdGpuDispatchPlan`]).

use thiserror::Error;

pub mod avbd;
pub mod formal_proofs;
pub mod garter_strap;
pub mod jiggle;
pub mod ogc;
pub mod plugin;
pub mod wet_hosiery_coupling;

/// Default fixed simulation frequency (Hz).
pub const DEFAULT_FIXED_HZ: f32 = 120.0;
/// Default fixed simulation timestep (seconds).
pub const DEFAULT_FIXED_DT: f32 = 1.0 / DEFAULT_FIXED_HZ;
/// Maximum allowed timestamp delta before jiggle chains reset to rest (seconds).
pub const MAX_TIMESTAMP_GAP_SECS: f32 = 0.1;

/// Errors returned by `avian-avbd-cloth` builders and validators.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum AvbdError {
    /// A constraint references a vertex index outside the mesh buffer.
    #[error("vertex index {index} out of bounds for vertex count {vertex_count}")]
    VertexIndexOutOfBounds {
        /// Out-of-bounds vertex index.
        index: usize,
        /// Number of vertices in the simulation buffer.
        vertex_count: usize,
    },
    /// A numeric parameter was non-finite or outside its valid domain.
    #[error("invalid parameter `{name}`: {reason}")]
    InvalidParameter {
        /// Parameter identifier.
        name: &'static str,
        /// Explanation of why the value is invalid.
        reason: String,
    },
    /// A strap control loop did not contain enough points to evaluate a spline.
    #[error("strap rig `{label}` requires at least 3 control points, found {count}")]
    InsufficientStrapControlPoints {
        /// Label of the offending strap rig.
        label: String,
        /// Actual number of control points provided.
        count: usize,
    },
    /// A mesh buffer length did not match expected topology or attribute counts.
    #[error("buffer length mismatch for `{name}`: expected {expected}, got {actual}")]
    BufferLengthMismatch {
        /// Logical buffer identifier.
        name: &'static str,
        /// Required element count.
        expected: usize,
        /// Provided element count.
        actual: usize,
    },
}

pub use avbd::{
    AvbdParams, AvbdSolver, AvbdStepStats, ClothPanelSpec, DihedralBendConstraint,
    DistanceConstraint, DistanceConstraintKind, GraphColoring, MAX_AVBD_ITERATIONS,
    MAX_CLOTH_GRID_VERTICES, PinConstraint,
};
pub use garter_strap::{
    GarterStrapRig, MAX_AREA_STRETCH, MAX_STRAP_SAMPLES, MIN_AREA_STRETCH,
    SkindentationContactBuffer, SkindentationContactVertex, StrapControlPoint, StrapDistanceQuery,
    StrapSample, ThighCapsuleProxy,
};
pub use jiggle::{
    MAX_JIGGLE_SUBSTEPS, SoftTissueCage, SoftTissueJiggleChain, SoftTissueNode,
    SpringJoint6DofDescriptor, VolumeTetrahedron,
};
pub use ogc::{
    MAX_OGC_PROJECTION_ITERATIONS, OgcConfig, OgcContact, OgcObstacle, OgcProjectionStats,
    OgcSolver,
};
pub use plugin::{
    AvbdClothConfig, AvbdClothMesh, AvbdClothSystems, AvbdGpuBufferLayout, AvbdGpuColorPass,
    AvbdGpuDispatchPlan, AvianAvbdClothPlugin, ClothContactField, MAX_AVBD_SUBSTEPS,
    SkindentationSurface, ThighCapsuleColliderProxy, build_headless_avbd_app,
};
pub use wet_hosiery_coupling::{
    WET_HOSIERY_KANI_HARNESS_COUNT, WetHosieryCouplingParams, WetHosieryCouplingState,
    apply_wet_skindentation_scale, compute_garter_tension_n, compute_skindentation_depth_m,
    compute_wet_effective_mass_kg, compute_wet_hosiery_response, compute_wet_jiggle_damping,
};
