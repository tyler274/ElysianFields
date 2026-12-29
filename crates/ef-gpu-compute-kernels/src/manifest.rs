//! Offline WESL compilation, `naga 30.0.2` validation, binding reflection, and
//! deterministic manifest reporting for all four compute kernels.

use std::collections::BTreeMap;

use ef_shader_lab::{
    CompiledShaderArtifact, ReflectedStructLayout, ShaderLabError, ShaderTargetBackend,
    ShaderValidationReport, WeslCompileOptions, WeslError, WeslFeatureFlags, compile_wesl_source,
    cross_compile_wgsl, reflect_struct_layout, validate_and_reflect_wgsl,
    verify_wesl_syntax_hygiene,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::abi::{
    DEFAULT_ACOUSTIC_RAY_COUNT, DEFAULT_RAIN_PARTICLE_COUNT, DEFAULT_TOKEN_SWARM_COUNT,
    DEFAULT_WETNESS_ELEMENT_COUNT, dispatch_groups_for,
};

/// Embedded WESL source for the rain and splash simulation kernel.
pub const WESL_GPU_RAIN_SPLASH_SIM: &str =
    include_str!("../assets/shaders/gpu_rain_splash_sim.wesl");

/// Embedded WESL source for the batched acoustic ray occlusion kernel.
pub const WESL_GPU_ACOUSTIC_RAY_BATCH: &str =
    include_str!("../assets/shaders/gpu_acoustic_ray_batch.wesl");

/// Embedded WESL source for the batched wetness rivulet ODE kernel.
pub const WESL_GPU_WETNESS_RIVULET_STEP: &str =
    include_str!("../assets/shaders/gpu_wetness_rivulet_step.wesl");

/// Embedded WESL source for the token swarm visibility compaction kernel.
pub const WESL_GPU_TOKEN_SWARM_COMPACT: &str =
    include_str!("../assets/shaders/gpu_token_swarm_compact.wesl");

/// Errors produced while compiling, validating, or reflecting compute kernels.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ComputeKernelError {
    /// WESL hygiene or module resolution error.
    #[error(transparent)]
    Wesl(#[from] WeslError),
    /// Downstream `naga` validation, reflection, or backend error.
    #[error(transparent)]
    ShaderLab(#[from] ShaderLabError),
}

/// Identifiers for the four portable `@workgroup_size(64, 1, 1)` compute kernels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ComputeKernelId {
    /// 65,536-particle wind-slanted raindrop advection and splash trigger kernel.
    RainSplashSim,
    /// Batched acoustic ray segment-vs-AABB/triangle intersection kernel.
    AcousticRayBatch,
    /// 16,384-element character/cloth wetness continuity ODE kernel.
    WetnessRivuletStep,
    /// 10,000-element token swarm visibility/alive compaction kernel.
    TokenSwarmCompact,
}

impl ComputeKernelId {
    /// All four compute kernels in deterministic manifest order.
    pub const ALL: [Self; 4] = [
        Self::RainSplashSim,
        Self::AcousticRayBatch,
        Self::WetnessRivuletStep,
        Self::TokenSwarmCompact,
    ];

    /// Stable kernel filename stem.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::RainSplashSim => "gpu_rain_splash_sim",
            Self::AcousticRayBatch => "gpu_acoustic_ray_batch",
            Self::WetnessRivuletStep => "gpu_wetness_rivulet_step",
            Self::TokenSwarmCompact => "gpu_token_swarm_compact",
        }
    }

    /// Canonical WESL package path.
    #[must_use]
    pub const fn module_path(self) -> &'static str {
        match self {
            Self::RainSplashSim => "package::gpu_rain_splash_sim",
            Self::AcousticRayBatch => "package::gpu_acoustic_ray_batch",
            Self::WetnessRivuletStep => "package::gpu_wetness_rivulet_step",
            Self::TokenSwarmCompact => "package::gpu_token_swarm_compact",
        }
    }

    /// Entry point function name declared in the shader.
    #[must_use]
    pub const fn entry_point(self) -> &'static str {
        match self {
            Self::RainSplashSim => "cs_rain_splash_sim",
            Self::AcousticRayBatch => "cs_acoustic_ray_batch",
            Self::WetnessRivuletStep => "cs_wetness_rivulet_step",
            Self::TokenSwarmCompact => "cs_token_swarm_compact",
        }
    }

    /// Embedded raw WESL source text.
    #[must_use]
    pub const fn wesl_source(self) -> &'static str {
        match self {
            Self::RainSplashSim => WESL_GPU_RAIN_SPLASH_SIM,
            Self::AcousticRayBatch => WESL_GPU_ACOUSTIC_RAY_BATCH,
            Self::WetnessRivuletStep => WESL_GPU_WETNESS_RIVULET_STEP,
            Self::TokenSwarmCompact => WESL_GPU_TOKEN_SWARM_COMPACT,
        }
    }

    /// Default element count for 1D dispatch sizing.
    #[must_use]
    pub const fn default_element_count(self) -> u32 {
        match self {
            Self::RainSplashSim => DEFAULT_RAIN_PARTICLE_COUNT,
            Self::AcousticRayBatch => DEFAULT_ACOUSTIC_RAY_COUNT,
            Self::WetnessRivuletStep => DEFAULT_WETNESS_ELEMENT_COUNT,
            Self::TokenSwarmCompact => DEFAULT_TOKEN_SWARM_COUNT,
        }
    }

    /// Default 1D workgroup dispatch count (`ceil_div(default_elements, 64)`).
    #[must_use]
    pub const fn default_dispatch_groups(self) -> u32 {
        dispatch_groups_for(self.default_element_count())
    }

    /// Expected binding count for resource reflection verification.
    #[must_use]
    pub const fn expected_binding_count(self) -> usize {
        match self {
            Self::RainSplashSim => 3,
            Self::AcousticRayBatch => 5,
            Self::WetnessRivuletStep => 3,
            Self::TokenSwarmCompact => 5,
        }
    }

    /// Resolve this WESL kernel into pure WGSL text using the provided feature flags.
    pub fn compile_wgsl(self, features: WeslFeatureFlags) -> Result<String, ComputeKernelError> {
        verify_wesl_syntax_hygiene(self.module_path(), self.wesl_source())?;
        let options = WeslCompileOptions::with_features(features);
        let extra = BTreeMap::new();
        let (wgsl, _order) =
            compile_wesl_source(self.module_path(), self.wesl_source(), &extra, &options)?;
        Ok(wgsl)
    }

    /// Compile, strictly validate via `naga 30.0.2`, reflect bindings, and emit
    /// WGSL + SPIR-V + MSL metrics for this kernel.
    pub fn validate(self) -> Result<KernelManifestEntry, ComputeKernelError> {
        self.validate_with_features(WeslFeatureFlags::default())
    }

    /// Compile and validate this kernel with explicit WESL feature flags.
    pub fn validate_with_features(
        self,
        features: WeslFeatureFlags,
    ) -> Result<KernelManifestEntry, ComputeKernelError> {
        let wgsl_source = self.compile_wgsl(features)?;
        let report = validate_and_reflect_wgsl(self.name(), &wgsl_source)?;
        Ok(KernelManifestEntry {
            kernel: self,
            default_elements: self.default_element_count(),
            default_dispatch_groups: self.default_dispatch_groups(),
            validation: report,
        })
    }

    /// Cross-compile this kernel to a specific target backend artifact.
    pub fn cross_compile(
        self,
        backend: ShaderTargetBackend,
    ) -> Result<CompiledShaderArtifact, ComputeKernelError> {
        let wgsl_source = self.compile_wgsl(WeslFeatureFlags::default())?;
        Ok(cross_compile_wgsl(self.name(), &wgsl_source, backend)?)
    }

    /// Reflect the byte size and field offsets of a named struct in this kernel.
    pub fn reflect_struct(
        self,
        struct_name: &str,
    ) -> Result<ReflectedStructLayout, ComputeKernelError> {
        let wgsl_source = self.compile_wgsl(WeslFeatureFlags::default())?;
        Ok(reflect_struct_layout(
            self.name(),
            &wgsl_source,
            struct_name,
        )?)
    }
}

/// Validation manifest record for one compute kernel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelManifestEntry {
    /// Kernel identifier.
    pub kernel: ComputeKernelId,
    /// Default element count for dispatch budgeting.
    pub default_elements: u32,
    /// Default 1D workgroup count (`ceil_div(default_elements, 64)`).
    pub default_dispatch_groups: u32,
    /// Full `naga 30.0.2` validation, binding reflection, and multi-backend report.
    pub validation: ShaderValidationReport,
}

/// Aggregate manifest covering all four compute kernels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputeKernelSuiteReport {
    /// Total kernels validated.
    pub total_kernels: usize,
    /// `true` when every kernel passed hygiene, validation, and all backends.
    pub all_valid: bool,
    /// Per-kernel manifest entries in canonical order.
    pub entries: Vec<KernelManifestEntry>,
    /// Deterministic FNV-1a 64-bit suite digest.
    pub suite_digest: u64,
}

/// Compile and strictly validate all four compute kernels via `naga 30.0.2`.
pub fn validate_all_kernels() -> Result<ComputeKernelSuiteReport, ComputeKernelError> {
    let mut entries = Vec::with_capacity(ComputeKernelId::ALL.len());
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for kernel in ComputeKernelId::ALL {
        let entry = kernel.validate()?;
        for &byte in entry.kernel.name().as_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
        }
        for &byte in &entry.validation.digest.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
        }
        entries.push(entry);
    }

    Ok(ComputeKernelSuiteReport {
        total_kernels: entries.len(),
        all_valid: true,
        entries,
        suite_digest: hash,
    })
}
