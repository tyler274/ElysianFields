//! Headless pure-Rust path-tracing core contracts, hardware tier selection,
//! pluggable upscaler/SVGF reconstruction, deterministic ReSTIR DI/GI/PT + NRC
//! simulation, BVH ray query with energy-conserving hosiery bounce, and
//! frame/VRAM budget audits.
//!
//! Aligns with the desktop opt-in `bevy_solari 0.20.1` bridge contract while
//! remaining completely free of GPU rendering backends.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod budgets;
pub mod bvh;
pub mod neural_pt_style_lock;
pub mod restir;
pub mod tiers;
pub mod upscaler;

use thiserror::Error;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    PathtraceBackendMode, PathtraceCameraTag, PathtraceSystemSet, PathtraceTierSelector,
    RenderPathtraceBevyPlugin, SubmitFrameBudgetSampleEvent, UpdatePathtraceCapabilitiesEvent,
    build_solari_lighting, evaluate_solari_bridge, prepare_pathtrace_camera_bundle,
    required_solari_features,
};

pub use budgets::{
    FrameBudgetReport, FrameTimingSample, TargetProfile, VramArenaUsage, audit_frame_budget,
};
pub use bvh::{
    Aabb, BvhNode, BvhNodeKind, BvhTree, HosieryBounceResult, Ray, RayHit, Triangle, Vec3,
    evaluate_hosiery_ray_bounce,
};
pub use neural_pt_style_lock::{
    CompactDualTlasReservoir, NEURAL_PT_BPS_SCALE, NEURAL_PT_KANI_HARNESS_COUNT,
    NeuralPtBackendPolicy, NeuralPtPolicyError, RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES,
    RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED, SemanticMaterialGuideClass,
    blend_radiance_style_lock_bps_pure, blend_semantic_material_radiance,
    resolve_neural_pt_backend, validate_dual_tlas_reservoir,
};
pub use restir::{
    NRC_ENTRY_VRAM_BYTES, NeuralRadianceCacheSim, NrcVoxelKey, PathSample, Reservoir, RngState,
    merge_reservoirs, pairwise_mis_weight, update_reservoir,
};
pub use tiers::{
    CapabilityLevel, FrameGenSupport, GraphicsApiKind, HardwareCapabilities, RenderTier,
    RtFeatureFlags, TierSelectionPlan, select_render_tier,
};
pub use upscaler::{
    DemodulatedGuideSet, DlssBackend, FsrBackend, OpenSvgfBackend, SvgfEdgeParams, UpscaleResult,
    UpscalerBackend, UpscalerBackendKind, UpscalerCapabilitySet, XeSsBackend,
    compute_svgf_edge_weight,
};

/// Errors emitted by headless path-tracing contracts and optical evaluations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PathTraceError {
    /// Caller supplied non-finite, negative, or otherwise invalid parameters.
    #[error("invalid path-tracing input: {0}")]
    InvalidInput(&'static str),
    /// A bounded frame or VRAM arena budget was exceeded.
    #[error("budget exceeded for {resource}: observed {observed}, limit {limit}")]
    BudgetExceeded {
        /// Name of the exceeded resource pool or metric.
        resource: &'static str,
        /// Observed value.
        observed: u64,
        /// Hard maximum permitted value.
        limit: u64,
    },
    /// Underlying cloth/hair/hosiery simulation error.
    #[error("hosiery simulation error: {0}")]
    Simulation(#[from] ef_cloth_hair_sim::SimError),
}
