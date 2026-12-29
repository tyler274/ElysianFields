//! Standalone, deterministic `O(N)` spatial-hash DFSPH fluid, Mixed-MPM / MLS-MPM
//! snow/elastoplastic/granular/fluid, and two-way wet-cloth coupling for
//! Bevy `0.20.1` and `avian3d 0.8.0`.
//!
//! All solvers avoid per-step heap churn after initialization, enforce finite
//! bounded numerical updates, forbid `unsafe` code, and remain `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod character_runoff;
pub mod dfsph;
pub mod fluid_particle_and_wetness_bounds;
pub mod mixed_mpm;
pub mod plugin;
pub mod spatial_hash;
pub mod wet_cloth;

use thiserror::Error;

pub use character_runoff::{
    CharacterRunoffConfig, CharacterRunoffState, RunoffZone, ShedDroplet, step_character_runoff,
};
pub use dfsph::{
    BoundarySample, DfsphConfig, DfsphMetrics, DfsphSolver, FluidBoundaryShape, RigidBodyImpulse,
    RigidBodyProxy, cubic_spline_grad, cubic_spline_w, sample_boundary_particles,
};
pub use fluid_particle_and_wetness_bounds::{
    DEFAULT_FLUID_PARTICLE_CAP, FLUID_BPS_SCALE, FLUID_WETNESS_BOUNDS_KANI_HARNESS_COUNT,
    FluidParticlePoolState, FluidPoolBoundsError, MAX_FLUID_PARTICLE_POOL_CAP, WetnessStepOutcome,
    clamp_porosity_bps_pure, clamp_wetness_bps_pure, retire_particles_bounded_pure,
    spawn_particles_bounded_pure, split_rain_absorption_and_runoff_pure,
    step_evaporation_decay_pure, step_wetness_rain_and_evap_pure,
};
pub use mixed_mpm::{
    MixedMpmConfig, MixedMpmMaterialMode, MixedMpmMetrics, MixedMpmParticle, MixedMpmSolver,
};
pub use plugin::{
    ActiveBoundaryProxies, AvianFluidSimConfig, AvianFluidSimPlugin, AvianFluidSimSet,
    DfsphFluidVolume, FluidBoundaryCollider, FluidGpuDispatchPlan, FluidTelemetry, FluidVolumeKind,
    GpuDispatchPass, GpuPassKind, MixedMpmVolume, PendingRigidImpulses, WetClothCouplingTarget,
    boundary_shape_from_collider,
};
pub use spatial_hash::{
    SpatialHashBufferLayout, SpatialHashConfig, SpatialHashGrid, cell_coords, cell_hash,
};
pub use wet_cloth::{
    ClothVertexProxy, ClothWetnessBuffer, WET_CLOTH_SHADER_CONTRACT, WetClothConfig,
    WetClothCoupler, WetClothEdge, WetClothParticles, WetClothState,
};

/// Errors returned when configuring or validating simulation solvers.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum FluidSimError {
    /// A configuration scalar was non-finite or outside its valid positive range.
    #[error("invalid configuration parameter `{name}`: {value} ({reason})")]
    InvalidConfig {
        /// Parameter name.
        name: &'static str,
        /// Supplied value.
        value: f32,
        /// Human-readable validation rule.
        reason: &'static str,
    },
    /// The spatial-hash table size was zero or not a power of two.
    #[error("spatial hash table_size must be a positive power of two, got {0}")]
    InvalidTableSize(usize),
    /// Grid dimensions exceeded a safe limit or contained a zero axis.
    #[error("invalid grid dimensions {0:?}: each axis must be in [2, 256]")]
    InvalidGridDimensions([usize; 3]),
    /// A particle or vertex slice contained inconsistent lengths.
    #[error("mismatched buffer lengths for `{context}`: expected {expected}, got {actual}")]
    LengthMismatch {
        /// Operation or buffer context.
        context: &'static str,
        /// Expected element count.
        expected: usize,
        /// Actual element count.
        actual: usize,
    },
    /// An edge index referenced a cloth vertex outside bounds.
    #[error("cloth edge index {index} out of bounds for {vertex_count} vertices")]
    InvalidEdgeIndex {
        /// Offending vertex index.
        index: usize,
        /// Number of vertices present.
        vertex_count: usize,
    },
}

#[inline]
pub(crate) fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub(crate) fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub(crate) fn vec3_scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
pub(crate) fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(crate) fn vec3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub(crate) fn vec3_len_sq(a: [f32; 3]) -> f32 {
    vec3_dot(a, a)
}

#[inline]
pub(crate) fn vec3_len(a: [f32; 3]) -> f32 {
    let x = f64::from(a[0]);
    let y = f64::from(a[1]);
    let z = f64::from(a[2]);
    (x * x + y * y + z * z).sqrt() as f32
}

#[inline]
pub(crate) fn vec3_clamp_len(a: [f32; 3], max_len: f32) -> [f32; 3] {
    if !a[0].is_finite() || !a[1].is_finite() || !a[2].is_finite() {
        return [0.0; 3];
    }
    if !max_len.is_finite() || max_len <= 0.0 {
        return [0.0; 3];
    }
    let len = f64::from(vec3_len(a));
    let max_f64 = f64::from(max_len);
    if len > max_f64 && len > 0.0 {
        let s = max_f64 / len;
        [
            (f64::from(a[0]) * s) as f32,
            (f64::from(a[1]) * s) as f32,
            (f64::from(a[2]) * s) as f32,
        ]
    } else {
        a
    }
}

#[inline]
pub(crate) fn quat_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let w = q[3];
    let uv = vec3_cross(u, v);
    let uuv = vec3_cross(u, uv);
    vec3_add(v, vec3_scale(vec3_add(vec3_scale(uv, w), uuv), 2.0))
}

#[inline]
pub(crate) fn quat_conj(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

#[inline]
pub(crate) fn check_positive_finite(name: &'static str, value: f32) -> Result<(), FluidSimError> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(FluidSimError::InvalidConfig {
            name,
            value,
            reason: "must be finite and > 0",
        })
    }
}

#[inline]
pub(crate) fn check_non_negative_finite(
    name: &'static str,
    value: f32,
) -> Result<(), FluidSimError> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(FluidSimError::InvalidConfig {
            name,
            value,
            reason: "must be finite and >= 0",
        })
    }
}
