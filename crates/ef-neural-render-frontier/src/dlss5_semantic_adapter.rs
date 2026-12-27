#![forbid(unsafe_code)]
//! DLSS 5 semantic material weight table (`0..=7`) and `TTB-DVSM`
//! zero-KV-cache `8DNA` cooperative-vector fast-weight tile coefficient packer.
//!
//! Directly reuses `ef_shader_lab::dlss5_neural_pt` constants and validators so
//! shader ABI, semantic class IDs, style-lock BPS, and Solari `0.20`
//! anti-radius-halving rules cannot drift.

use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_SEMANTIC_CLASS_COUNT, DLSS5_UNIFORM_BYTES,
    Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms, Dlss5ShaderError,
    SEMANTIC_CLASS_CLEAR_VINYL, SEMANTIC_CLASS_DEFAULT, SEMANTIC_CLASS_FOIL,
    SEMANTIC_CLASS_GEMSTONE, SEMANTIC_CLASS_HOSIERY, SEMANTIC_CLASS_SATIN, SEMANTIC_CLASS_SKIN,
    SEMANTIC_CLASS_VELVET, clamp_energy_bps, is_valid_semantic_class, spatial_halving_policy_valid,
    style_lock_blend_bps_valid, validate_dlss5_radiance_uniforms,
    validate_dlss5_ray_recon_uniforms, verify_uniform_16_byte_alignment,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::coop_vec_mlp::COOP_VEC_TILE_WIDTH;

/// Hard maximum absolute value permitted for packed `TTB-DVSM` fast weights.
pub const DVSM_FAST_WEIGHT_ABS_MAX: f32 = 2.0;

/// Maximum number of tiles allowed in a single packed fast-weight buffer.
pub const DVSM_MAX_FAST_WEIGHT_TILES: usize = 65_536;

/// Byte size of one `vec4<f32>` fast-weight coefficient slot (`16` bytes).
pub const DVSM_FAST_WEIGHT_SLOT_BYTES: usize = 16;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const DLSS5_ADAPTER_KANI_HARNESS_COUNT: usize = 2;

/// Typed 3D semantic material class matching `ef-shader-lab` shader IDs `0..=7`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u32)]
pub enum Dlss5SemanticClass {
    Default = SEMANTIC_CLASS_DEFAULT,
    Skin = SEMANTIC_CLASS_SKIN,
    Hosiery = SEMANTIC_CLASS_HOSIERY,
    Velvet = SEMANTIC_CLASS_VELVET,
    Satin = SEMANTIC_CLASS_SATIN,
    ClearVinyl = SEMANTIC_CLASS_CLEAR_VINYL,
    Gemstone = SEMANTIC_CLASS_GEMSTONE,
    Foil = SEMANTIC_CLASS_FOIL,
}

impl Dlss5SemanticClass {
    /// All 8 canonical semantic classes in exact `0..=7` shader order.
    pub const ALL: [Self; DLSS5_SEMANTIC_CLASS_COUNT as usize] = [
        Self::Default,
        Self::Skin,
        Self::Hosiery,
        Self::Velvet,
        Self::Satin,
        Self::ClearVinyl,
        Self::Gemstone,
        Self::Foil,
    ];

    /// Numeric shader class ID (`0..=7`).
    #[must_use]
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// Converts a raw shader `u32` class ID into a typed semantic class.
    #[must_use]
    pub const fn from_id(class_id: u32) -> Option<Self> {
        match class_id {
            SEMANTIC_CLASS_DEFAULT => Some(Self::Default),
            SEMANTIC_CLASS_SKIN => Some(Self::Skin),
            SEMANTIC_CLASS_HOSIERY => Some(Self::Hosiery),
            SEMANTIC_CLASS_VELVET => Some(Self::Velvet),
            SEMANTIC_CLASS_SATIN => Some(Self::Satin),
            SEMANTIC_CLASS_CLEAR_VINYL => Some(Self::ClearVinyl),
            SEMANTIC_CLASS_GEMSTONE => Some(Self::Gemstone),
            SEMANTIC_CLASS_FOIL => Some(Self::Foil),
            _ => None,
        }
    }
}

/// Deterministic integer-BPS weight profile for a single semantic material class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticClassWeightProfile {
    pub class_id: u32,
    pub label: &'static str,
    pub multi_bounce_gain_bps: u32,
    pub subsurface_weight_bps: u32,
    pub specular_preserve_bps: u32,
    pub transparency_mask_bps: u32,
}

/// Canonical 8-entry semantic material weight table matching `ef-shader-lab`.
pub const SEMANTIC_CLASS_WEIGHT_TABLE: [SemanticClassWeightProfile;
    DLSS5_SEMANTIC_CLASS_COUNT as usize] = [
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_DEFAULT,
        label: "default",
        multi_bounce_gain_bps: 2_500,
        subsurface_weight_bps: 0,
        specular_preserve_bps: 5_000,
        transparency_mask_bps: 0,
    },
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_SKIN,
        label: "skin",
        multi_bounce_gain_bps: 3_200,
        subsurface_weight_bps: 7_500,
        specular_preserve_bps: 6_500,
        transparency_mask_bps: 0,
    },
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_HOSIERY,
        label: "hosiery",
        multi_bounce_gain_bps: 2_800,
        subsurface_weight_bps: 3_500,
        specular_preserve_bps: 8_500,
        transparency_mask_bps: 8_000,
    },
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_VELVET,
        label: "velvet",
        multi_bounce_gain_bps: 3_000,
        subsurface_weight_bps: 2_000,
        specular_preserve_bps: 6_000,
        transparency_mask_bps: 0,
    },
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_SATIN,
        label: "satin",
        multi_bounce_gain_bps: 3_100,
        subsurface_weight_bps: 0,
        specular_preserve_bps: 8_800,
        transparency_mask_bps: 0,
    },
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_CLEAR_VINYL,
        label: "clear_vinyl",
        multi_bounce_gain_bps: 3_400,
        subsurface_weight_bps: 0,
        specular_preserve_bps: 9_400,
        transparency_mask_bps: 6_500,
    },
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_GEMSTONE,
        label: "gemstone",
        multi_bounce_gain_bps: 3_800,
        subsurface_weight_bps: 1_500,
        specular_preserve_bps: 9_800,
        transparency_mask_bps: 9_000,
    },
    SemanticClassWeightProfile {
        class_id: SEMANTIC_CLASS_FOIL,
        label: "foil",
        multi_bounce_gain_bps: 4_000,
        subsurface_weight_bps: 0,
        specular_preserve_bps: 9_600,
        transparency_mask_bps: 0,
    },
];

/// Looks up the canonical weight profile for a raw shader semantic class ID.
#[must_use]
pub const fn semantic_class_profile(class_id: u32) -> Option<SemanticClassWeightProfile> {
    if !is_valid_semantic_class(class_id) {
        return None;
    }
    Some(SEMANTIC_CLASS_WEIGHT_TABLE[class_id as usize])
}

/// Validates a `TTB-DVSM` tile header: strictly zero KV-cache, non-empty,
/// aligned to `COOP_VEC_TILE_WIDTH` (`8`), and within the tile buffer cap.
#[must_use]
pub const fn is_valid_dvsm_tile_header(tile_count: usize, kv_cache_bytes: usize) -> bool {
    kv_cache_bytes == 0
        && tile_count > 0
        && tile_count <= DVSM_MAX_FAST_WEIGHT_TILES
        && tile_count.is_multiple_of(COOP_VEC_TILE_WIDTH)
}

/// Typed error returned by the DLSS 5 semantic & `TTB-DVSM` tile packer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Dlss5AdapterError {
    /// Non-zero KV-cache requested (forbidden for `TTB-DVSM`).
    #[error("TTB-DVSM forbids non-zero KV cache (got {observed_bytes} bytes)")]
    KvCacheForbidden { observed_bytes: usize },
    /// Tile count was zero, exceeded the cap, or was not a multiple of `8`.
    #[error("invalid DVSM tile count {tile_count} (must be 1..={max} and multiple of 8)")]
    InvalidTileCount { tile_count: usize, max: usize },
    /// At least one fast-weight coefficient was `NaN`, infinite, or out of bounds.
    #[error("invalid fast-weight coefficient at slot {slot} component {component}")]
    InvalidCoefficient { slot: usize, component: usize },
    /// Semantic class ID outside `0..=7`.
    #[error("unknown DLSS 5 semantic class id {class_id}")]
    UnknownSemanticClass { class_id: u32 },
    /// Uniform validation failed in `ef-shader-lab`.
    #[error("shader uniform validation failed: {0}")]
    UniformValidation(String),
}

impl From<Dlss5ShaderError> for Dlss5AdapterError {
    fn from(err: Dlss5ShaderError) -> Self {
        Self::UniformValidation(err.to_string())
    }
}

/// Packed, 16-byte-aligned `TTB-DVSM` zero-KV-cache fast-weight tile buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackedDvsmFastWeights {
    pub tile_width: usize,
    pub tile_count: usize,
    pub kv_cache_bytes: usize,
    pub byte_len: usize,
    pub coefficients: Vec<[f32; 4]>,
}

/// Validates and packs `TTB-DVSM` fast-weight tile coefficients into a
/// 16-byte-aligned, zero-KV-cache buffer aligned to `COOP_VEC_TILE_WIDTH` (`8`).
pub fn pack_dvsm_fast_weight_tiles(
    coefficients: &[[f32; 4]],
    kv_cache_bytes: usize,
) -> Result<PackedDvsmFastWeights, Dlss5AdapterError> {
    if kv_cache_bytes != 0 {
        return Err(Dlss5AdapterError::KvCacheForbidden {
            observed_bytes: kv_cache_bytes,
        });
    }
    if !is_valid_dvsm_tile_header(coefficients.len(), kv_cache_bytes) {
        return Err(Dlss5AdapterError::InvalidTileCount {
            tile_count: coefficients.len(),
            max: DVSM_MAX_FAST_WEIGHT_TILES,
        });
    }
    for (slot, coeff) in coefficients.iter().enumerate() {
        for (component, &val) in coeff.iter().enumerate() {
            if !val.is_finite() || val.abs() > DVSM_FAST_WEIGHT_ABS_MAX {
                return Err(Dlss5AdapterError::InvalidCoefficient { slot, component });
            }
        }
    }
    let byte_len = coefficients.len() * DVSM_FAST_WEIGHT_SLOT_BYTES;
    debug_assert!(verify_uniform_16_byte_alignment(byte_len as u32));

    Ok(PackedDvsmFastWeights {
        tile_width: COOP_VEC_TILE_WIDTH,
        tile_count: coefficients.len(),
        kv_cache_bytes: 0,
        byte_len,
        coefficients: coefficients.to_vec(),
    })
}

/// Validates an end-to-end DLSS 5 + `TTB-DVSM` dispatch configuration against
/// `ef-shader-lab` ABI alignment, style-lock BPS, Solari anti-radius-halving,
/// and semantic class bounds.
pub fn validate_dlss5_adapter_dispatch(
    radiance_uniforms: &Dlss5NeuralRadianceUniforms,
    ray_recon_uniforms: &Dlss5RayReconUniforms,
    semantic_class_id: u32,
    packed: &PackedDvsmFastWeights,
) -> Result<SemanticClassWeightProfile, Dlss5AdapterError> {
    let profile = semantic_class_profile(semantic_class_id).ok_or(
        Dlss5AdapterError::UnknownSemanticClass {
            class_id: semantic_class_id,
        },
    )?;

    if !verify_uniform_16_byte_alignment(core::mem::size_of::<Dlss5NeuralRadianceUniforms>() as u32)
        || core::mem::size_of::<Dlss5NeuralRadianceUniforms>() != DLSS5_UNIFORM_BYTES
        || core::mem::size_of::<Dlss5RayReconUniforms>() != DLSS5_UNIFORM_BYTES
    {
        return Err(Dlss5AdapterError::UniformValidation(
            "uniform struct ABI mismatch".to_owned(),
        ));
    }

    if !style_lock_blend_bps_valid(radiance_uniforms.style_lock_bps) {
        return Err(Dlss5AdapterError::UniformValidation(
            "style_lock_bps out of bounds".to_owned(),
        ));
    }
    if !spatial_halving_policy_valid(ray_recon_uniforms.forbid_spatial_radius_halving) {
        return Err(Dlss5AdapterError::UniformValidation(
            "spatial radius halving forbidden".to_owned(),
        ));
    }
    validate_dlss5_radiance_uniforms(radiance_uniforms)?;
    validate_dlss5_ray_recon_uniforms(ray_recon_uniforms)?;

    if packed.kv_cache_bytes != 0 {
        return Err(Dlss5AdapterError::KvCacheForbidden {
            observed_bytes: packed.kv_cache_bytes,
        });
    }
    if !is_valid_dvsm_tile_header(packed.tile_count, packed.kv_cache_bytes) {
        return Err(Dlss5AdapterError::InvalidTileCount {
            tile_count: packed.tile_count,
            max: DVSM_MAX_FAST_WEIGHT_TILES,
        });
    }
    if packed.tile_width != COOP_VEC_TILE_WIDTH {
        return Err(Dlss5AdapterError::InvalidTileCount {
            tile_count: packed.tile_width,
            max: COOP_VEC_TILE_WIDTH,
        });
    }
    if packed.coefficients.len() != packed.tile_count {
        return Err(Dlss5AdapterError::InvalidTileCount {
            tile_count: packed.coefficients.len(),
            max: packed.tile_count,
        });
    }
    let expected_bytes = packed
        .tile_count
        .saturating_mul(DVSM_FAST_WEIGHT_SLOT_BYTES);
    if packed.byte_len != expected_bytes {
        return Err(Dlss5AdapterError::UniformValidation(
            "packed byte_len does not match tile_count".to_owned(),
        ));
    }
    for (slot, coeff) in packed.coefficients.iter().enumerate() {
        for (component, &val) in coeff.iter().enumerate() {
            if !val.is_finite() || val.abs() > DVSM_FAST_WEIGHT_ABS_MAX {
                return Err(Dlss5AdapterError::InvalidCoefficient { slot, component });
            }
        }
    }
    if packed.tile_count != radiance_uniforms.num_fast_weight_tiles as usize {
        return Err(Dlss5AdapterError::UniformValidation(
            "num_fast_weight_tiles does not match packed buffer".to_owned(),
        ));
    }

    debug_assert!(clamp_energy_bps(profile.multi_bounce_gain_bps) <= DLSS5_MAX_STYLE_LOCK_BPS);
    Ok(profile)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_dvsm_tile_pack_zero_kv_and_16b_aligned() {
        let tile_count: usize = kani::any();
        let kv_cache_bytes: usize = kani::any();
        let valid = is_valid_dvsm_tile_header(tile_count, kv_cache_bytes);
        if valid {
            assert!(kv_cache_bytes == 0);
            assert!(tile_count > 0 && tile_count <= DVSM_MAX_FAST_WEIGHT_TILES);
            assert!(tile_count % COOP_VEC_TILE_WIDTH == 0);
            let byte_len = tile_count * DVSM_FAST_WEIGHT_SLOT_BYTES;
            assert!(byte_len % 16 == 0);
        } else {
            assert!(
                kv_cache_bytes != 0
                    || tile_count == 0
                    || tile_count > DVSM_MAX_FAST_WEIGHT_TILES
                    || tile_count % COOP_VEC_TILE_WIDTH != 0
            );
        }
    }

    #[kani::proof]
    fn proof_semantic_class_table_and_style_lock_exact() {
        let class_id: u32 = kani::any();
        let bps: u32 = kani::any();
        let forbid_halving: u32 = kani::any();
        assert!(
            semantic_class_profile(class_id).is_some() == (class_id < DLSS5_SEMANTIC_CLASS_COUNT)
        );
        assert!(clamp_energy_bps(bps) <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(spatial_halving_policy_valid(forbid_halving) == (forbid_halving == 1));
    }
}
