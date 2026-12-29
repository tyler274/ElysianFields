//! Tier-to-Solari 0.20 lighting policy contracts and dieletric/roughness invariants.
//!
//! This module does not re-implement upstream Solari kernels (dual-TLAS temporal MIS,
//! 48-byte unified reservoirs, or GPU instance setup passes). It enforces policy rules
//! and maps [`PlatformRenderTarget`] viewport plans onto those upstream contracts.

use ef_render_viewport_plan::{
    PlatformRenderTarget, RenderPassKind, ViewportRenderPlan, plan_viewport_render_graph,
};
use serde::{Deserialize, Serialize};

use crate::SolariError;

/// Byte stride of upstream Solari 0.20 unified reservoirs when opt-in mode is active.
pub const UPSTREAM_UNIFIED_RESERVOIR_BYTES: u64 = 48;

/// Default minimum perceptual roughness at which a primary vertex may accept ReSTIR reuse.
pub const DEFAULT_PRIMARY_VERTEX_ROUGHNESS_MIN: f32 = 0.08;

/// Dielectric specular sampling probability floor at zero roughness.
pub const DIELECTRIC_SPECULAR_FLOOR: f32 = 0.5;

/// Default scene active-light threshold that triggers opt-in unified ReSTIR on desktop.
pub const DEFAULT_MANY_LIGHT_THRESHOLD: u32 = 64;

/// ReSTIR scheduling policy paired with upstream Solari 0.20 pipelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SolariRestirPolicy {
    /// Default Tier-1 policy: disable ReSTIR when DLSS-RR v4.5 handles reconstruction.
    OffWithDlssRr45,
    /// Opt-in 48-byte unified reservoir path for heavy many-light or non-DLSS-RR tiers.
    UnifiedOptIn,
    /// Disabled entirely for constrained mobile or browser WebGPU raster paths.
    DisabledMobileWebGpu,
}

impl SolariRestirPolicy {
    /// Stable lowercase identifier for deterministic digests and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OffWithDlssRr45 => "off_with_dlss_rr_45",
            Self::UnifiedOptIn => "unified_opt_in",
            Self::DisabledMobileWebGpu => "disabled_mobile_webgpu",
        }
    }

    /// Whether upstream unified reservoir allocations are expected under this policy.
    #[must_use]
    pub const fn uses_unified_reservoir(self) -> bool {
        matches!(self, Self::UnifiedOptIn)
    }
}

/// Upstream Solari 0.20 resource and pass hooks required by a lighting policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SolariHookContract {
    /// Whether dual-TLAS (`current` + `previous`) tracking is active.
    pub dual_tlas_enabled: bool,
    /// Upstream `setup_tlas_instances` compute pass hook requirement.
    pub gpu_setup_tlas_instances: bool,
    /// Upstream `AtomicSparseBufferVec` resource hook requirement.
    pub atomic_sparse_buffer_vec: bool,
}

/// Validated policy contract linking a render tier to upstream Solari 0.20 features.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolariPolicyConfig {
    /// Target viewport platform profile.
    pub target: PlatformRenderTarget,
    /// Selected ReSTIR mode for this tier.
    pub restir_policy: SolariRestirPolicy,
    /// Hard-banned toggle: must always remain `false` to prevent denoiser correlation artifacts.
    pub allow_spatial_radius_halving: bool,
    /// Whether DLSS-RR v4.5 neural reconstruction is active on this configuration.
    pub dlss_rr_45_active: bool,
    /// Expected unified reservoir byte stride (`48` for `UnifiedOptIn`, `0` otherwise).
    pub unified_reservoir_bytes: u64,
    /// Upstream Solari 0.20 compute/buffer hook requirements.
    pub hooks: SolariHookContract,
    /// Minimum primary-vertex perceptual roughness eligible for ReSTIR reuse.
    pub primary_vertex_roughness_min: f32,
    /// Whether the dielectric specular lobe sampling probability boost is active.
    pub dielectric_specular_boost_enabled: bool,
    /// Maximum path-traced bounce depth permitted for this tier.
    pub max_bounces: u8,
    /// Base samples per pixel allocated before VRPT redistribution.
    pub samples_per_pixel: u8,
    /// Active light count threshold triggering unified ReSTIR opt-in.
    pub many_light_threshold: u32,
}

/// Build the canonical Solari 0.20 policy for a given platform and scene light count.
#[must_use]
pub fn policy_for_platform(
    target: PlatformRenderTarget,
    dlss_rr_45_available: bool,
    active_light_count: u32,
) -> SolariPolicyConfig {
    match target {
        PlatformRenderTarget::DesktopHardwareRt => {
            let use_unified =
                !dlss_rr_45_available || active_light_count >= DEFAULT_MANY_LIGHT_THRESHOLD;
            let restir_policy = if use_unified {
                SolariRestirPolicy::UnifiedOptIn
            } else {
                SolariRestirPolicy::OffWithDlssRr45
            };
            SolariPolicyConfig {
                target,
                restir_policy,
                allow_spatial_radius_halving: false,
                dlss_rr_45_active: dlss_rr_45_available,
                unified_reservoir_bytes: if use_unified {
                    UPSTREAM_UNIFIED_RESERVOIR_BYTES
                } else {
                    0
                },
                hooks: SolariHookContract {
                    dual_tlas_enabled: true,
                    gpu_setup_tlas_instances: true,
                    atomic_sparse_buffer_vec: true,
                },
                primary_vertex_roughness_min: DEFAULT_PRIMARY_VERTEX_ROUGHNESS_MIN,
                dielectric_specular_boost_enabled: true,
                max_bounces: 4,
                samples_per_pixel: 2,
                many_light_threshold: DEFAULT_MANY_LIGHT_THRESHOLD,
            }
        }
        PlatformRenderTarget::MobileHybridRt => {
            let use_unified = active_light_count >= 16;
            let restir_policy = if use_unified {
                SolariRestirPolicy::UnifiedOptIn
            } else {
                SolariRestirPolicy::DisabledMobileWebGpu
            };
            SolariPolicyConfig {
                target,
                restir_policy,
                allow_spatial_radius_halving: false,
                dlss_rr_45_active: false,
                unified_reservoir_bytes: if use_unified {
                    UPSTREAM_UNIFIED_RESERVOIR_BYTES
                } else {
                    0
                },
                hooks: SolariHookContract {
                    dual_tlas_enabled: true,
                    gpu_setup_tlas_instances: true,
                    atomic_sparse_buffer_vec: false,
                },
                primary_vertex_roughness_min: 0.16,
                dielectric_specular_boost_enabled: true,
                max_bounces: 2,
                samples_per_pixel: 1,
                many_light_threshold: 16,
            }
        }
        PlatformRenderTarget::BrowserWebGpuPbr => SolariPolicyConfig {
            target,
            restir_policy: SolariRestirPolicy::DisabledMobileWebGpu,
            allow_spatial_radius_halving: false,
            dlss_rr_45_active: false,
            unified_reservoir_bytes: 0,
            hooks: SolariHookContract {
                dual_tlas_enabled: false,
                gpu_setup_tlas_instances: false,
                atomic_sparse_buffer_vec: false,
            },
            primary_vertex_roughness_min: 1.0,
            dielectric_specular_boost_enabled: false,
            max_bounces: 0,
            samples_per_pixel: 0,
            many_light_threshold: u32::MAX,
        },
    }
}

/// Validate a [`SolariPolicyConfig`] against all Solari 0.20 contract invariants.
pub fn validate_policy(config: &SolariPolicyConfig) -> Result<(), SolariError> {
    if config.allow_spatial_radius_halving {
        return Err(SolariError::SpatialRadiusHalvingBanned);
    }
    if !config.primary_vertex_roughness_min.is_finite()
        || !(0.0..=1.0).contains(&config.primary_vertex_roughness_min)
    {
        return Err(SolariError::InvalidPolicy(
            "primary_vertex_roughness_min must be finite within 0.0..=1.0",
        ));
    }
    if config.restir_policy == SolariRestirPolicy::OffWithDlssRr45 && !config.dlss_rr_45_active {
        return Err(SolariError::InvalidPolicy(
            "OffWithDlssRr45 requires dlss_rr_45_active to be true",
        ));
    }
    if config.restir_policy.uses_unified_reservoir() {
        if config.unified_reservoir_bytes != UPSTREAM_UNIFIED_RESERVOIR_BYTES {
            return Err(SolariError::InvalidPolicy(
                "UnifiedOptIn requires 48-byte upstream unified reservoir stride",
            ));
        }
    } else if config.unified_reservoir_bytes != 0 {
        return Err(SolariError::InvalidPolicy(
            "non-UnifiedOptIn policy must declare 0 unified_reservoir_bytes",
        ));
    }
    if config.target == PlatformRenderTarget::BrowserWebGpuPbr {
        if config.restir_policy != SolariRestirPolicy::DisabledMobileWebGpu {
            return Err(SolariError::InvalidPolicy(
                "BrowserWebGpuPbr must disable ReSTIR",
            ));
        }
        if config.hooks.dual_tlas_enabled {
            return Err(SolariError::InvalidPolicy(
                "BrowserWebGpuPbr cannot enable dual-TLAS hardware ray tracing",
            ));
        }
    }
    Ok(())
}

/// Evaluate whether a primary vertex meets the policy roughness gate for ReSTIR reuse.
pub fn primary_vertex_eligible_for_restir(
    perceptual_roughness: f32,
    config: &SolariPolicyConfig,
) -> Result<bool, SolariError> {
    validate_policy(config)?;
    if !perceptual_roughness.is_finite() || !(0.0..=1.0).contains(&perceptual_roughness) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "perceptual_roughness must be finite within 0.0..=1.0",
        ));
    }
    Ok(config.restir_policy.uses_unified_reservoir()
        && perceptual_roughness >= config.primary_vertex_roughness_min)
}

/// Compute dielectric specular-lobe sampling probability:
/// `max(energy_prob, mix(0.5, energy_prob, perceptual_roughness))`.
///
/// Boosts mirror-like and low-roughness dielectrics to prevent specular undersampling
/// while converging smoothly to the energy-proportional ratio on rough surfaces.
pub fn specular_lobe_sampling_probability(
    spec_lum: f32,
    diff_lum: f32,
    perceptual_roughness: f32,
) -> Result<f32, SolariError> {
    if !spec_lum.is_finite() || spec_lum < 0.0 {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "spec_lum must be finite and non-negative",
        ));
    }
    if !diff_lum.is_finite() || diff_lum < 0.0 {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "diff_lum must be finite and non-negative",
        ));
    }
    if !perceptual_roughness.is_finite() || !(0.0..=1.0).contains(&perceptual_roughness) {
        return Err(SolariError::NonFiniteOrOutOfRange(
            "perceptual_roughness must be finite within 0.0..=1.0",
        ));
    }

    let spec = f64::from(spec_lum);
    let diff = f64::from(diff_lum);
    let total = spec + diff;
    let energy_prob = if total > 0.0 {
        ((spec / total) as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let boosted = DIELECTRIC_SPECULAR_FLOOR * (1.0 - perceptual_roughness)
        + energy_prob * perceptual_roughness;
    Ok(energy_prob.max(boosted).clamp(0.0, 1.0))
}

/// Cross-reference between a planned viewport frame graph and its Solari 0.20 policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolariViewportMapping {
    /// Target render platform.
    pub target: PlatformRenderTarget,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
    /// Total pass count emitted by `ef-render-viewport-plan`.
    pub planned_pass_count: usize,
    /// Whether `PathTraceAndRestir` is scheduled in the frame graph.
    pub has_path_trace_pass: bool,
    /// Whether `RayReconstructionUpscale` is scheduled in the frame graph.
    pub has_reconstruction_pass: bool,
    /// Whether frame-time and VRAM budgets both passed upstream planning.
    pub viewport_budgets_ok: bool,
    /// Validated Solari 0.20 lighting policy contract.
    pub policy: SolariPolicyConfig,
}

/// Map a viewport render graph from `ef-render-viewport-plan` to a validated Solari 0.20 policy.
pub fn map_viewport_plan_to_solari(
    target: PlatformRenderTarget,
    width: u32,
    height: u32,
    hero_count: usize,
    dlss_rr_45_available: bool,
    active_light_count: u32,
) -> Result<SolariViewportMapping, SolariError> {
    let plan: ViewportRenderPlan = plan_viewport_render_graph(target, width, height, hero_count);
    let policy = policy_for_platform(target, dlss_rr_45_available, active_light_count);
    validate_policy(&policy)?;

    let has_path_trace_pass = plan
        .passes
        .iter()
        .any(|node| node.kind == RenderPassKind::PathTraceAndRestir);
    let has_reconstruction_pass = plan
        .passes
        .iter()
        .any(|node| node.kind == RenderPassKind::RayReconstructionUpscale);

    Ok(SolariViewportMapping {
        target,
        width: plan.width,
        height: plan.height,
        planned_pass_count: plan.passes.len(),
        has_path_trace_pass,
        has_reconstruction_pass,
        viewport_budgets_ok: plan.frame_budget_ok && plan.vram_budget_ok,
        policy,
    })
}
