//! Solari `0.20` paired with native clean-room DLSS 5 3D-guided neural
//! radiance and ray reconstruction policy contracts.
//!
//! Reuses `ef_shader_lab::dlss5_neural_pt` constants (`0..=7` semantic classes,
//! `0..=10_000` BPS style-lock) and `crate::policy::{SolariPolicyConfig,
//! UPSTREAM_UNIFIED_RESERVOIR_BYTES, validate_policy}`.
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats.

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_MAX_STYLE_LOCK_BPS, is_valid_semantic_class, style_lock_blend_bps_valid,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::SolariError;
use crate::policy::{SolariPolicyConfig, UPSTREAM_UNIFIED_RESERVOIR_BYTES, validate_policy};

/// Minimum allowed fixed-point exposure in milli-EV (`-16.0 EV`).
pub const MIN_EXPOSURE_EV_MILLI: i32 = -16_000;

/// Maximum allowed fixed-point exposure in milli-EV (`+16.0 EV`).
pub const MAX_EXPOSURE_EV_MILLI: i32 = 16_000;

/// Expected unified compact reservoir stride in bytes (`48`).
pub const SOLARI_DLSS5_RESERVOIR_BYTES: u32 = UPSTREAM_UNIFIED_RESERVOIR_BYTES as u32;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const SOLARI_DLSS5_KANI_HARNESS_COUNT: usize = 2;

/// Hardware compute capability classification for neural PT pass selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolariComputeCapability {
    /// Desktop/capable device exposing hardware ray tracing and neural compute.
    HardwareRtAndNeuralCompute,
    /// Mobile or WebGPU target without hardware RT or neural compute support.
    MobileOrWebGpuFallback,
}

/// Active rendering path selected after policy validation and fallback checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolariDlss5FallbackMode {
    /// Full native Solari 0.20 + 3D-guided neural radiance & reconstruction passes.
    NativeDlss5NeuralPt,
    /// Safe native PBR fallback when RT/neural compute is unavailable.
    NativePbrFallback,
}

/// Validated configuration pairing Solari `0.20` with native DLSS 5 passes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolariDlss5PolicyConfig {
    /// Underlying upstream Solari `0.20` policy configuration.
    pub base_policy: SolariPolicyConfig,
    /// Enable 3D-guided multi-bounce neural radiance compute pass.
    pub enable_neural_radiance_pass: bool,
    /// Enable full-resolution spatiotemporal neural ray reconstruction pass.
    pub enable_neural_ray_recon_pass: bool,
    /// Hard-banned flag: must always remain `false` (no spatial radius halving).
    pub allow_spatial_radius_halving: bool,
    /// Compact unified reservoir stride (must equal `48` when neural passes active).
    pub unified_reservoir_bytes: u32,
    /// Zero-NaN fixed-point exposure in milli-EV (`-16_000..=16_000`).
    pub exposure_ev_milli: i32,
    /// Artist style-lock blend in BPS (`0..=10_000`).
    pub style_lock_bps: u32,
    /// Bitmask over semantic material guide classes `0..=7` (default `0xff`).
    pub semantic_class_mask: u8,
}

/// Errors emitted when validating a [`SolariDlss5PolicyConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SolariDlss5PolicyError {
    /// Underlying Solari `0.20` policy failed validation.
    #[error("base solari policy invalid: {0}")]
    BasePolicy(#[from] SolariError),
    /// Spatial radius halving is forbidden under Solari `0.20` + DLSS 5 policy.
    #[error("spatial radius halving is strictly banned in Solari 0.20 DLSS 5 policy")]
    SpatialRadiusHalvingBanned,
    /// Reservoir stride disagreed with the `48`-byte unified ABI.
    #[error("invalid unified reservoir stride {actual} (expected {expected})")]
    InvalidReservoirStride {
        /// Observed byte stride.
        actual: u32,
        /// Required byte stride (`48`).
        expected: u32,
    },
    /// Exposure fell outside finite fixed-point milli-EV bounds.
    #[error("exposure {exposure_ev_milli} mEV outside [{min_ev}, {max_ev}]")]
    ExposureOutOfRange {
        /// Observed exposure value.
        exposure_ev_milli: i32,
        /// Lower ceiling.
        min_ev: i32,
        /// Upper ceiling.
        max_ev: i32,
    },
    /// Style-lock blend exceeded `10_000` BPS.
    #[error("style-lock {style_lock_bps} bps exceeds max {max_bps} bps")]
    StyleLockOutOfBounds {
        /// Observed BPS value.
        style_lock_bps: u32,
        /// Hard maximum (`10_000`).
        max_bps: u32,
    },
    /// Semantic material class bit exceeded `0..=7`.
    #[error("semantic material class id {class_id} is outside 0..=7")]
    SemanticClassOutOfRange {
        /// Invalid class ID.
        class_id: u32,
    },
}

/// Pure scalar invariant check for Solari + DLSS 5 policy bounds.
#[must_use]
pub const fn validate_dlss5_policy_scalars_pure(
    allow_spatial_radius_halving: bool,
    unified_reservoir_bytes: u32,
    style_lock_bps: u32,
    exposure_ev_milli: i32,
) -> bool {
    !allow_spatial_radius_halving
        && unified_reservoir_bytes == SOLARI_DLSS5_RESERVOIR_BYTES
        && style_lock_blend_bps_valid(style_lock_bps)
        && exposure_ev_milli >= MIN_EXPOSURE_EV_MILLI
        && exposure_ev_milli <= MAX_EXPOSURE_EV_MILLI
}

/// Pure platform/capability fallback selector.
#[must_use]
pub const fn select_solari_fallback_mode_pure(
    is_mobile_or_webgpu: bool,
    has_hw_rt_neural_compute: bool,
) -> SolariDlss5FallbackMode {
    if is_mobile_or_webgpu || !has_hw_rt_neural_compute {
        SolariDlss5FallbackMode::NativePbrFallback
    } else {
        SolariDlss5FallbackMode::NativeDlss5NeuralPt
    }
}

/// Validates a semantic material class index against `ef_shader_lab::dlss5_neural_pt`.
pub const fn validate_semantic_class_id(class_id: u32) -> Result<(), SolariDlss5PolicyError> {
    if is_valid_semantic_class(class_id) {
        Ok(())
    } else {
        Err(SolariDlss5PolicyError::SemanticClassOutOfRange { class_id })
    }
}

/// Validates a [`SolariDlss5PolicyConfig`] against upstream Solari `0.20` and
/// clean-room DLSS 5 neural pass invariants.
pub fn validate_solari_dlss5_policy(
    cfg: &SolariDlss5PolicyConfig,
) -> Result<(), SolariDlss5PolicyError> {
    validate_policy(&cfg.base_policy)?;
    if cfg.allow_spatial_radius_halving {
        return Err(SolariDlss5PolicyError::SpatialRadiusHalvingBanned);
    }
    let neural_active = cfg.enable_neural_radiance_pass || cfg.enable_neural_ray_recon_pass;
    if neural_active && cfg.unified_reservoir_bytes != SOLARI_DLSS5_RESERVOIR_BYTES {
        return Err(SolariDlss5PolicyError::InvalidReservoirStride {
            actual: cfg.unified_reservoir_bytes,
            expected: SOLARI_DLSS5_RESERVOIR_BYTES,
        });
    }
    if cfg.exposure_ev_milli < MIN_EXPOSURE_EV_MILLI
        || cfg.exposure_ev_milli > MAX_EXPOSURE_EV_MILLI
    {
        return Err(SolariDlss5PolicyError::ExposureOutOfRange {
            exposure_ev_milli: cfg.exposure_ev_milli,
            min_ev: MIN_EXPOSURE_EV_MILLI,
            max_ev: MAX_EXPOSURE_EV_MILLI,
        });
    }
    if !style_lock_blend_bps_valid(cfg.style_lock_bps) {
        return Err(SolariDlss5PolicyError::StyleLockOutOfBounds {
            style_lock_bps: cfg.style_lock_bps,
            max_bps: DLSS5_MAX_STYLE_LOCK_BPS,
        });
    }
    Ok(())
}

/// Validates `cfg` and resolves whether the target executes native DLSS 5
/// neural passes or falls back cleanly to [`SolariDlss5FallbackMode::NativePbrFallback`].
pub fn resolve_solari_dlss5_mode(
    platform: PlatformRenderTarget,
    capability: SolariComputeCapability,
    cfg: &SolariDlss5PolicyConfig,
) -> Result<SolariDlss5FallbackMode, SolariDlss5PolicyError> {
    validate_solari_dlss5_policy(cfg)?;
    let neural_active = cfg.enable_neural_radiance_pass || cfg.enable_neural_ray_recon_pass;
    if !neural_active {
        return Ok(SolariDlss5FallbackMode::NativePbrFallback);
    }
    let is_mobile_or_webgpu = matches!(
        platform,
        PlatformRenderTarget::MobileHybridRt | PlatformRenderTarget::BrowserWebGpuPbr
    );
    let has_hw = matches!(
        capability,
        SolariComputeCapability::HardwareRtAndNeuralCompute
    );
    Ok(select_solari_fallback_mode_pure(
        is_mobile_or_webgpu,
        has_hw,
    ))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// scalar policy validator bans radius halving, wrong reservoir strides,
    /// out-of-range style lock, and out-of-range exposure.
    #[kani::proof]
    fn proof_dlss5_policy_bans_halving_bad_stride_and_out_of_range() {
        let allow_halving: bool = kani::any();
        let reservoir_bytes: u32 = kani::any();
        let style_lock_bps: u32 = kani::any();
        let exposure_ev_milli: i32 = kani::any();

        let ok = validate_dlss5_policy_scalars_pure(
            allow_halving,
            reservoir_bytes,
            style_lock_bps,
            exposure_ev_milli,
        );
        if ok {
            assert!(!allow_halving);
            assert!(reservoir_bytes == SOLARI_DLSS5_RESERVOIR_BYTES);
            assert!(style_lock_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
            assert!(exposure_ev_milli >= MIN_EXPOSURE_EV_MILLI);
            assert!(exposure_ev_milli <= MAX_EXPOSURE_EV_MILLI);
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// mobile/WebGPU or missing HW RT/neural compute always selects `NativePbrFallback`.
    #[kani::proof]
    fn proof_mobile_webgpu_always_selects_native_pbr_fallback() {
        let is_mobile_or_webgpu: bool = kani::any();
        let has_hw: bool = kani::any();
        let mode = select_solari_fallback_mode_pure(is_mobile_or_webgpu, has_hw);
        if is_mobile_or_webgpu || !has_hw {
            assert!(mode == SolariDlss5FallbackMode::NativePbrFallback);
        } else {
            assert!(mode == SolariDlss5FallbackMode::NativeDlss5NeuralPt);
        }
    }
}
