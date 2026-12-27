//! Clean-room 3D-guided neural path-tracing reservoir invariants, semantic
//! material style-lock blending, and zero-proprietary-blob backend policy.
//!
//! Informed strictly by published research (ReSTIR PT temporal MIS, Bevy 0.20
//! Solari architecture, neural radiance caching, and test-time fast-weight
//! denoising). Zero proprietary binaries, zero `unsafe`, zero `HashMap`, zero
//! floats, `wasm32`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Exact byte stride of a compact dual-TLAS ReSTIR PT reservoir record.
pub const RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES: usize = 48;

/// Spatial radius halving is explicitly forbidden under the Solari 0.20 contract.
pub const RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED: bool = false;

/// Exact basis-points denominator representing `100.00%` style lock.
pub const NEURAL_PT_BPS_SCALE: u16 = 10_000;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const NEURAL_PT_KANI_HARNESS_COUNT: usize = 2;

/// 3D-guided semantic material class controlling neural radiance style-lock weights.
///
/// IDs strictly align with `ef-shader-lab` and `ef-neural-render-frontier` (`0..=7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticMaterialGuideClass {
    /// Generic default dielectric/surface (`0`).
    Default,
    /// Subsurface-scattering skin shading (`1`).
    Skin,
    /// Sheer-to-opaque hosiery transmission and Fresnel sheen (`2`).
    Hosiery,
    /// Anisotropic low-sheen velvet cloth (`3`).
    Velvet,
    /// Specular anisotropic satin cloth (`4`).
    Satin,
    /// Thin dielectric clear vinyl straps and overlays (`5`).
    ClearVinyl,
    /// High-IOR refractive gemstone and intaglio facets (`6`).
    Gemstone,
    /// Metallic card foil and star-charm specular highlights (`7`).
    Foil,
}

impl SemanticMaterialGuideClass {
    /// All eight canonical semantic material guide classes (`0..=7`).
    pub const ALL: [Self; 8] = [
        Self::Default,
        Self::Skin,
        Self::Hosiery,
        Self::Velvet,
        Self::Satin,
        Self::ClearVinyl,
        Self::Gemstone,
        Self::Foil,
    ];

    /// Stable numeric guide buffer identifier (`0..=7`).
    #[must_use]
    pub const fn id(self) -> u8 {
        match self {
            Self::Default => 0,
            Self::Skin => 1,
            Self::Hosiery => 2,
            Self::Velvet => 3,
            Self::Satin => 4,
            Self::ClearVinyl => 5,
            Self::Gemstone => 6,
            Self::Foil => 7,
        }
    }

    /// Resolves a numeric ID (`0..=7`) to its semantic material class.
    #[must_use]
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(Self::Default),
            1 => Some(Self::Skin),
            2 => Some(Self::Hosiery),
            3 => Some(Self::Velvet),
            4 => Some(Self::Satin),
            5 => Some(Self::ClearVinyl),
            6 => Some(Self::Gemstone),
            7 => Some(Self::Foil),
            _ => None,
        }
    }

    /// Default artist style-lock blend weight in BPS (`0..=10_000`).
    #[must_use]
    pub const fn default_style_lock_bps(self) -> u16 {
        match self {
            Self::Default => 5_000,
            Self::Skin => 7_500,
            Self::Hosiery => 8_000,
            Self::Velvet => 6_500,
            Self::Satin => 7_000,
            Self::ClearVinyl => 8_500,
            Self::Gemstone => 9_000,
            Self::Foil => 9_200,
        }
    }
}

/// Zero-proprietary-blob neural path-tracing backend selection policy.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum NeuralPtBackendPolicy {
    /// Default clean-room native Bevy/Solari neural guide pipeline.
    #[default]
    NativeBevySolariNeural,
    /// Headless deterministic CPU/reference neural guide evaluation.
    CleanRoomOfflineReference,
    /// Optional external runtime probe (falls back natively when absent).
    OptionalExternalSdkProbe,
}

impl NeuralPtBackendPolicy {
    /// Returns `true` only when the policy attempts to probe an external SDK.
    #[must_use]
    pub const fn requires_external_probe(self) -> bool {
        matches!(self, Self::OptionalExternalSdkProbe)
    }
}

/// Resolves the active neural path-tracing backend, always falling back to
/// [`NeuralPtBackendPolicy::NativeBevySolariNeural`] when an external SDK is absent.
#[must_use]
pub const fn resolve_neural_pt_backend(
    preferred: NeuralPtBackendPolicy,
    external_sdk_present: bool,
) -> NeuralPtBackendPolicy {
    if matches!(preferred, NeuralPtBackendPolicy::OptionalExternalSdkProbe) && !external_sdk_present
    {
        NeuralPtBackendPolicy::NativeBevySolariNeural
    } else {
        preferred
    }
}

/// Compact `48`-byte dual-TLAS ReSTIR PT temporal MIS reservoir record.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactDualTlasReservoir {
    /// Deterministic path sample hash/identifier.
    pub sample_id: u64,
    /// Dual-TLAS rebuild epoch counter for temporal invalidation.
    pub tlas_pair_epoch: u32,
    /// Effective sample multiplicity (`M`).
    pub m_count: u32,
    /// Accumulated resampling weight sum in micro-units.
    pub weight_sum_micro: u64,
    /// Target PDF evaluation in micro-units.
    pub target_pdf_micro: u64,
    /// Temporal/pairwise MIS weight in basis points (`0..=10_000`).
    pub mis_weight_bps: u16,
    /// Semantic material guide class ID (`0..=6`).
    pub semantic_class_id: u8,
    /// Forbidden flag: must always remain `0` (no spatial radius halving).
    pub spatial_radius_halved: u8,
    /// Reserved alignment padding (must be `0`).
    pub reserved_flags: u32,
    /// Reconnection shift Jacobian in micro-units.
    pub jacobian_micro: u64,
}

const _: () = {
    assert!(
        core::mem::size_of::<CompactDualTlasReservoir>() == RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES
    );
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, sample_id) == 0);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, tlas_pair_epoch) == 8);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, m_count) == 12);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, weight_sum_micro) == 16);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, target_pdf_micro) == 24);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, mis_weight_bps) == 32);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, semantic_class_id) == 34);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, spatial_radius_halved) == 35);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, reserved_flags) == 36);
    assert!(core::mem::offset_of!(CompactDualTlasReservoir, jacobian_micro) == 40);
};

/// Validation errors raised by neural PT reservoir and guide contracts.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NeuralPtPolicyError {
    /// Spatial radius halving was attempted in violation of Solari 0.20 policy.
    #[error("spatial radius halving is strictly forbidden in dual-TLAS ReSTIR PT")]
    SpatialRadiusHalvingForbidden,
    /// MIS weight exceeded `10_000` BPS (`1.0`).
    #[error("MIS weight {mis_weight_bps} bps exceeds max {max_bps} bps")]
    MisWeightOutOfBounds {
        /// Observed MIS weight.
        mis_weight_bps: u16,
        /// Hard maximum (`10_000`).
        max_bps: u16,
    },
    /// Positive accumulated weight paired with zero target PDF.
    #[error("invalid reservoir weight: positive weight_sum requires positive target_pdf")]
    InvalidReservoirWeight,
    /// Unknown semantic material guide class ID outside `0..=6`.
    #[error("unknown semantic material guide class id: {class_id}")]
    UnknownSemanticClass {
        /// Invalid numeric ID.
        class_id: u8,
    },
    /// Non-zero reserved flags encountered.
    #[error("reserved reservoir flags must be zero (got 0x{flags:08x})")]
    NonZeroReservedFlags {
        /// Invalid reserved flag bits.
        flags: u32,
    },
}

/// Validates a [`CompactDualTlasReservoir`] against size, weight, MIS,
/// semantic class, and no-radius-halving invariants.
pub fn validate_dual_tlas_reservoir(
    reservoir: &CompactDualTlasReservoir,
) -> Result<(), NeuralPtPolicyError> {
    if reservoir.spatial_radius_halved != 0 {
        return Err(NeuralPtPolicyError::SpatialRadiusHalvingForbidden);
    }
    if reservoir.mis_weight_bps > NEURAL_PT_BPS_SCALE {
        return Err(NeuralPtPolicyError::MisWeightOutOfBounds {
            mis_weight_bps: reservoir.mis_weight_bps,
            max_bps: NEURAL_PT_BPS_SCALE,
        });
    }
    if reservoir.weight_sum_micro > 0
        && (reservoir.target_pdf_micro == 0
            || reservoir.m_count == 0
            || reservoir.jacobian_micro == 0
            || reservoir.tlas_pair_epoch == 0)
    {
        return Err(NeuralPtPolicyError::InvalidReservoirWeight);
    }
    if SemanticMaterialGuideClass::from_id(reservoir.semantic_class_id).is_none() {
        return Err(NeuralPtPolicyError::UnknownSemanticClass {
            class_id: reservoir.semantic_class_id,
        });
    }
    if reservoir.reserved_flags != 0 {
        return Err(NeuralPtPolicyError::NonZeroReservedFlags {
            flags: reservoir.reserved_flags,
        });
    }
    Ok(())
}

/// Pure zero-NaN energy-conserving convex blend between base path-traced
/// radiance and 3D-guided neural radiance using artist style-lock BPS.
///
/// Guarantees `min(base, neural) <= result <= max(base, neural)` for all inputs.
#[must_use]
pub const fn blend_radiance_style_lock_bps_pure(
    base_radiance_micro: u64,
    neural_radiance_micro: u64,
    style_lock_bps: u16,
) -> u64 {
    let w = if style_lock_bps > NEURAL_PT_BPS_SCALE {
        NEURAL_PT_BPS_SCALE as u128
    } else {
        style_lock_bps as u128
    };
    let inv_w = (NEURAL_PT_BPS_SCALE as u128) - w;
    let base = base_radiance_micro as u128;
    let neural = neural_radiance_micro as u128;
    let blended = (base * w + neural * inv_w) / (NEURAL_PT_BPS_SCALE as u128);
    blended as u64
}

/// Blends radiance using the default style-lock weight for `material_class`.
#[must_use]
pub const fn blend_semantic_material_radiance(
    material_class: SemanticMaterialGuideClass,
    base_radiance_micro: u64,
    neural_radiance_micro: u64,
) -> u64 {
    blend_radiance_style_lock_bps_pure(
        base_radiance_micro,
        neural_radiance_micro,
        material_class.default_style_lock_bps(),
    )
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// convex style-lock radiance blend is always bounded between `min` and `max`.
    #[kani::proof]
    fn proof_style_lock_blend_is_energy_conserving_convex_bound() {
        let base: u64 = kani::any();
        let neural: u64 = kani::any();
        let lock_bps: u16 = kani::any();

        let blended = blend_radiance_style_lock_bps_pure(base, neural, lock_bps);
        let lo = if base < neural { base } else { neural };
        let hi = if base > neural { base } else { neural };
        assert!(blended >= lo);
        assert!(blended <= hi);
    }

    /// Unconditional proof (zero assumption escapes):
    /// spatial radius halving and MIS weights above `10_000` BPS always fail closed.
    #[kani::proof]
    fn proof_reservoir_validator_bans_radius_halving_and_bounds_mis() {
        let spatial_radius_halved: u8 = kani::any();
        let mis_weight_bps: u16 = kani::any();
        let semantic_class_id: u8 = kani::any();
        let target_pdf_micro: u64 = kani::any();
        let m_count: u32 = kani::any();
        let reserved_flags: u32 = kani::any();
        let reservoir = CompactDualTlasReservoir {
            sample_id: 1,
            tlas_pair_epoch: 1,
            m_count,
            weight_sum_micro: 100,
            target_pdf_micro,
            mis_weight_bps,
            semantic_class_id,
            spatial_radius_halved,
            reserved_flags,
            jacobian_micro: 1_000_000,
        };
        let res = validate_dual_tlas_reservoir(&reservoir);
        if spatial_radius_halved != 0
            || mis_weight_bps > NEURAL_PT_BPS_SCALE
            || target_pdf_micro == 0
            || m_count == 0
            || semantic_class_id > 7
            || reserved_flags != 0
        {
            assert!(res.is_err());
        } else {
            assert!(res.is_ok());
        }
    }
}
