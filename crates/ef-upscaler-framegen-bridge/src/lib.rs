//! Vendor-agnostic DLSS/XeSS/FSR/DLSS-RR/MetalFX/WebGPU upscaler and
//! frame-generation planner with Halton (2, 3) jitter sequences, hosiery reactive
//! masks, G32 Solari ReSTIR-off-by-default enforcement, and latency/VRAM budgets.

#![forbid(unsafe_code)]

pub mod backend;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod error;
pub mod framegen;
pub mod jitter;
pub mod report;
pub mod streamline_dlss5;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    AdvanceUpscalerFrameCommand, UpdateUpscalerConfigCommand, UpscalerCameraTag,
    UpscalerFramegenBevyPlugin, UpscalerFramegenConfigResource, UpscalerFramegenSystemSet,
    build_temporal_camera_usages, recommended_temporal_msaa,
};

pub use backend::{
    BackendCapabilities, CapabilityFlags, CapabilityMatrixEntry, GpuVendor, MAX_DIMENSION_PX,
    NegotiatedUpscaler, QualityPreset, UpscalerBackend, build_capability_matrix,
    negotiate_upscaler, validate_resolution,
};
pub use error::UpscalerError;
pub use framegen::{
    FrameGenInputRequirements, FrameGenMode, FrameGenPlan, FrameGenRequest, ReflexPacingMode,
    UiBypassPlan, audit_framegen_requirements, default_latency_cap_ms,
    estimate_end_to_end_latency_ms, estimate_framegen_overhead_ms, estimate_framegen_vram_mb,
    plan_frame_generation, validate_ui_bypass_strict,
};
pub use jitter::{
    G32_MANY_LIGHT_RESTIR_THRESHOLD, JitterSample, JitterSequence, MAX_JITTER_PHASE_COUNT,
    ReactiveMaskDirective, ReactiveMaskFlags, RestirIntegrationMode, RestirUpscalerPolicy,
    build_reactive_mask_directive, generate_halton_jitter_sequence, halton_value,
    reactive_flags_from_reservoir, resolve_restir_policy, validate_restir_policy,
};
pub use report::{
    UpscalerFramegenReport, run_upscaler_framegen_showcase, run_upscaler_framegen_showcase_json,
};
pub use streamline_dlss5::{
    Dlss5NeuralGuideConfig, EXTENSION_BUFFER_TYPE_BASE, MAX_STYLE_LOCK_BPS,
    STREAMLINE_REF_SDK_VERSION, SemanticMaterialClass, SemanticMaterialGuideWeight,
    StreamlineBridgeError, StreamlineBufferType, StreamlineCommonConstants, StreamlineFeatureId,
    StreamlineResourceLifecycle, StreamlineResourceTag, StreamlineRuntimeMode, StreamlineSdkProbe,
    build_dlss5_resource_tags, canonical_semantic_material_table, probe_streamline_runtime,
    validate_common_constants, validate_dlss5_guide_config, validate_dlss5_guide_scalars,
};
