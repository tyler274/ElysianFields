#![forbid(unsafe_code)]
//! Clean-room DLSS 5 3D-guided neural path tracing WGSL shader sources,
//! 16-byte-aligned uniform contracts, and `naga 30.0.2` multi-backend
//! validation (`WGSL`, `SPIR-V`, `MSL`).

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::reflector::{
    CompiledShaderArtifact, ShaderLabError, ShaderTargetBackend, ShaderValidationReport,
    cross_compile_wgsl, reflect_struct_layout, validate_and_reflect_wgsl,
};

/// Embedded WGSL source for the 3D-guided multi-bounce neural radiance shader.
pub const DLSS5_NEURAL_RADIANCE_WGSL: &str =
    include_str!("../assets/shaders/dlss5_3d_guided_neural_radiance.wgsl");

/// Embedded WGSL source for the spatiotemporal neural ray reconstruction shader.
pub const DLSS5_NEURAL_RAY_RECON_WGSL: &str =
    include_str!("../assets/shaders/dlss5_neural_ray_reconstruction.wgsl");

/// Expected aligned byte size of both DLSS 5 uniform structs.
pub const DLSS5_UNIFORM_BYTES: usize = 64;

/// Maximum supported viewport width/height in pixels for safe signed indexing.
pub const DLSS5_MAX_VIEWPORT_DIM: u32 = 16_384;

/// Cooperative-vector tile alignment for `num_fast_weight_tiles`.
pub const DLSS5_FAST_WEIGHT_TILE_ALIGN: u32 = 8;

/// Maximum number of `TTB-DVSM` fast-weight tiles supported per dispatch.
pub const DLSS5_MAX_FAST_WEIGHT_TILES: u32 = 65_536;

/// Maximum artist style-lock blend in basis points (`10_000` = 100%).
pub const DLSS5_MAX_STYLE_LOCK_BPS: u32 = 10_000;

/// Number of supported 3D semantic material classes (`0..=7`).
pub const DLSS5_SEMANTIC_CLASS_COUNT: u32 = 8;

/// Semantic material class: default generic dielectric/surface.
pub const SEMANTIC_CLASS_DEFAULT: u32 = 0;
/// Semantic material class: skin with subsurface warmth.
pub const SEMANTIC_CLASS_SKIN: u32 = 1;
/// Semantic material class: sheer/opaque hosiery weave.
pub const SEMANTIC_CLASS_HOSIERY: u32 = 2;
/// Semantic material class: velvet retroreflective fabric.
pub const SEMANTIC_CLASS_VELVET: u32 = 3;
/// Semantic material class: satin anisotropic sheen.
pub const SEMANTIC_CLASS_SATIN: u32 = 4;
/// Semantic material class: clear vinyl strap/trim.
pub const SEMANTIC_CLASS_CLEAR_VINYL: u32 = 5;
/// Semantic material class: refractive gemstone.
pub const SEMANTIC_CLASS_GEMSTONE: u32 = 6;
/// Semantic material class: metallic foil surface.
pub const SEMANTIC_CLASS_FOIL: u32 = 7;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const DLSS5_SHADER_KANI_HARNESS_COUNT: usize = 2;

/// Validates that a WGSL uniform struct byte size is positive and 16-byte aligned.
#[must_use]
pub const fn verify_uniform_16_byte_alignment(byte_size: u32) -> bool {
    byte_size > 0 && byte_size.is_multiple_of(16)
}

/// Returns `true` iff `class_id` names one of the 8 valid semantic material classes.
#[must_use]
pub const fn is_valid_semantic_class(class_id: u32) -> bool {
    class_id < DLSS5_SEMANTIC_CLASS_COUNT
}

/// Returns `true` iff `bps` is within `0..=10_000` basis points.
#[must_use]
pub const fn style_lock_blend_bps_valid(bps: u32) -> bool {
    bps <= DLSS5_MAX_STYLE_LOCK_BPS
}

/// Clamps any energy/style-lock BPS value to `0..=10_000`.
#[must_use]
pub const fn clamp_energy_bps(bps: u32) -> u32 {
    if bps > DLSS5_MAX_STYLE_LOCK_BPS {
        DLSS5_MAX_STYLE_LOCK_BPS
    } else {
        bps
    }
}

/// Returns `true` iff spatial radius halving is explicitly forbidden (`== 1`).
#[must_use]
pub const fn spatial_halving_policy_valid(forbid_spatial_radius_halving: u32) -> bool {
    forbid_spatial_radius_halving == 1
}

/// Host uniform block matching `Dlss5NeuralRadianceUniforms` (`64` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dlss5NeuralRadianceUniforms {
    pub width: u32,
    pub height: u32,
    pub frame_index: u32,
    pub style_lock_bps: u32,
    pub max_radiance_clamp: f32,
    pub multi_bounce_gain: f32,
    pub semantic_guide_weight: f32,
    pub dvsm_fast_weight_scale: f32,
    pub history_blend_alpha: f32,
    pub energy_conservation_cap: f32,
    pub num_fast_weight_tiles: u32,
    pub reset_history: u32,
    pub class_boost_pad: [f32; 4],
}

impl Default for Dlss5NeuralRadianceUniforms {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            frame_index: 0,
            style_lock_bps: 2_500,
            max_radiance_clamp: 16.0,
            multi_bounce_gain: 1.0,
            semantic_guide_weight: 0.85,
            dvsm_fast_weight_scale: 0.65,
            history_blend_alpha: 0.12,
            energy_conservation_cap: 0.95,
            num_fast_weight_tiles: 8,
            reset_history: 0,
            class_boost_pad: [1.0, 1.0, 1.0, 0.0],
        }
    }
}

/// Host uniform block matching `Dlss5RayReconUniforms` (`64` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dlss5RayReconUniforms {
    pub width: u32,
    pub height: u32,
    pub frame_index: u32,
    pub reset_history: u32,
    pub temporal_alpha_min: f32,
    pub temporal_alpha_max: f32,
    pub reactive_weight: f32,
    pub transparency_preserve_weight: f32,
    pub micro_detail_strength: f32,
    pub max_output_radiance: f32,
    pub forbid_spatial_radius_halving: u32,
    pub pad0: u32,
    pub jitter_and_pad: [f32; 4],
}

impl Default for Dlss5RayReconUniforms {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            frame_index: 0,
            reset_history: 0,
            temporal_alpha_min: 0.08,
            temporal_alpha_max: 0.85,
            reactive_weight: 0.90,
            transparency_preserve_weight: 0.80,
            micro_detail_strength: 0.50,
            max_output_radiance: 16.0,
            forbid_spatial_radius_halving: 1,
            pad0: 0,
            jitter_and_pad: [0.0; 4],
        }
    }
}

/// Typed validation error for DLSS 5 shader uniforms and `naga` compilation.
#[derive(Debug, Error)]
pub enum Dlss5ShaderError {
    /// Uniform dimensions must be non-zero.
    #[error("invalid viewport dimensions {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
    /// Uniform field exceeded allowed numeric bounds or was non-finite.
    #[error("invalid uniform field '{field}'")]
    InvalidUniformField { field: &'static str },
    /// Uniform ABI struct size did not match expected 64 bytes / 16-byte alignment.
    #[error("uniform struct '{name}' byte size mismatch: expected {expected}, got {actual}")]
    UniformLayoutMismatch {
        name: &'static str,
        expected: u32,
        actual: u32,
    },
    /// Spatial radius halving was illegally enabled.
    #[error("spatial radius halving is forbidden in DLSS 5 neural ray reconstruction")]
    SpatialRadiusHalvingForbidden,
    /// Underlying `naga` parse, validation, or cross-compilation error.
    #[error(transparent)]
    ShaderLab(#[from] ShaderLabError),
}

/// Validates host uniform values for `dlss5_3d_guided_neural_radiance.wgsl`.
pub fn validate_dlss5_radiance_uniforms(
    u: &Dlss5NeuralRadianceUniforms,
) -> Result<(), Dlss5ShaderError> {
    if u.width == 0
        || u.height == 0
        || u.width > DLSS5_MAX_VIEWPORT_DIM
        || u.height > DLSS5_MAX_VIEWPORT_DIM
    {
        return Err(Dlss5ShaderError::InvalidDimensions {
            width: u.width,
            height: u.height,
        });
    }
    if !style_lock_blend_bps_valid(u.style_lock_bps) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "style_lock_bps",
        });
    }
    if !u.max_radiance_clamp.is_finite()
        || u.max_radiance_clamp <= 0.0
        || u.max_radiance_clamp > 64.0
    {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "max_radiance_clamp",
        });
    }
    if !u.multi_bounce_gain.is_finite() || u.multi_bounce_gain < 0.0 || u.multi_bounce_gain > 4.0 {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "multi_bounce_gain",
        });
    }
    if !u.semantic_guide_weight.is_finite() || !(0.0..=1.0).contains(&u.semantic_guide_weight) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "semantic_guide_weight",
        });
    }
    if !u.dvsm_fast_weight_scale.is_finite() || !(0.0..=2.0).contains(&u.dvsm_fast_weight_scale) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "dvsm_fast_weight_scale",
        });
    }
    if !u.history_blend_alpha.is_finite() || !(0.0..=1.0).contains(&u.history_blend_alpha) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "history_blend_alpha",
        });
    }
    if !u.energy_conservation_cap.is_finite() || !(0.0..=1.0).contains(&u.energy_conservation_cap) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "energy_conservation_cap",
        });
    }
    if u.num_fast_weight_tiles == 0
        || u.num_fast_weight_tiles > DLSS5_MAX_FAST_WEIGHT_TILES
        || !u
            .num_fast_weight_tiles
            .is_multiple_of(DLSS5_FAST_WEIGHT_TILE_ALIGN)
    {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "num_fast_weight_tiles",
        });
    }
    if u.reset_history > 1 {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "reset_history",
        });
    }
    if !u.class_boost_pad.iter().all(|v| v.is_finite()) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "class_boost_pad",
        });
    }
    Ok(())
}

/// Validates host uniform values for `dlss5_neural_ray_reconstruction.wgsl`.
pub fn validate_dlss5_ray_recon_uniforms(
    u: &Dlss5RayReconUniforms,
) -> Result<(), Dlss5ShaderError> {
    if u.width == 0
        || u.height == 0
        || u.width > DLSS5_MAX_VIEWPORT_DIM
        || u.height > DLSS5_MAX_VIEWPORT_DIM
    {
        return Err(Dlss5ShaderError::InvalidDimensions {
            width: u.width,
            height: u.height,
        });
    }
    if !spatial_halving_policy_valid(u.forbid_spatial_radius_halving) {
        return Err(Dlss5ShaderError::SpatialRadiusHalvingForbidden);
    }
    if !u.temporal_alpha_min.is_finite() || !(0.0..=1.0).contains(&u.temporal_alpha_min) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "temporal_alpha_min",
        });
    }
    if !u.temporal_alpha_max.is_finite()
        || !(u.temporal_alpha_min..=1.0).contains(&u.temporal_alpha_max)
    {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "temporal_alpha_max",
        });
    }
    if !u.reactive_weight.is_finite() || !(0.0..=1.0).contains(&u.reactive_weight) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "reactive_weight",
        });
    }
    if !u.transparency_preserve_weight.is_finite()
        || !(0.0..=1.0).contains(&u.transparency_preserve_weight)
    {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "transparency_preserve_weight",
        });
    }
    if !u.micro_detail_strength.is_finite() || !(0.0..=1.0).contains(&u.micro_detail_strength) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "micro_detail_strength",
        });
    }
    if !u.max_output_radiance.is_finite()
        || u.max_output_radiance <= 0.0
        || u.max_output_radiance > 64.0
    {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "max_output_radiance",
        });
    }
    if u.reset_history > 1 {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "reset_history",
        });
    }
    if !u.jitter_and_pad.iter().all(|v| v.is_finite()) {
        return Err(Dlss5ShaderError::InvalidUniformField {
            field: "jitter_and_pad",
        });
    }
    Ok(())
}

// Compile-time ABI offset checks matching the WGSL uniform struct layouts.
const _: () = {
    assert!(core::mem::size_of::<Dlss5NeuralRadianceUniforms>() == DLSS5_UNIFORM_BYTES);
    assert!(core::mem::offset_of!(Dlss5NeuralRadianceUniforms, style_lock_bps) == 12);
    assert!(core::mem::offset_of!(Dlss5NeuralRadianceUniforms, max_radiance_clamp) == 16);
    assert!(core::mem::offset_of!(Dlss5NeuralRadianceUniforms, history_blend_alpha) == 32);
    assert!(core::mem::offset_of!(Dlss5NeuralRadianceUniforms, num_fast_weight_tiles) == 40);
    assert!(core::mem::offset_of!(Dlss5NeuralRadianceUniforms, class_boost_pad) == 48);

    assert!(core::mem::size_of::<Dlss5RayReconUniforms>() == DLSS5_UNIFORM_BYTES);
    assert!(core::mem::offset_of!(Dlss5RayReconUniforms, reset_history) == 12);
    assert!(core::mem::offset_of!(Dlss5RayReconUniforms, temporal_alpha_min) == 16);
    assert!(core::mem::offset_of!(Dlss5RayReconUniforms, micro_detail_strength) == 32);
    assert!(core::mem::offset_of!(Dlss5RayReconUniforms, forbid_spatial_radius_halving) == 40);
    assert!(core::mem::offset_of!(Dlss5RayReconUniforms, jitter_and_pad) == 48);
};

/// Multi-backend `naga 30.0.2` validation report for both DLSS 5 shaders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dlss5ShaderSuiteReport {
    pub radiance_report: ShaderValidationReport,
    pub ray_recon_report: ShaderValidationReport,
    pub radiance_uniform_bytes: u32,
    pub ray_recon_uniform_bytes: u32,
    pub spirv_verified: bool,
    pub msl_verified: bool,
    pub wgsl_roundtrip_verified: bool,
}

fn verify_one_dlss5_shader(
    name: &'static str,
    source: &'static str,
    uniform_struct_name: &'static str,
) -> Result<(ShaderValidationReport, u32), Dlss5ShaderError> {
    let report = validate_and_reflect_wgsl(name, source)?;
    let layout = reflect_struct_layout(name, source, uniform_struct_name)?;
    let expected = DLSS5_UNIFORM_BYTES as u32;
    if layout.byte_size != expected || !verify_uniform_16_byte_alignment(layout.byte_size) {
        return Err(Dlss5ShaderError::UniformLayoutMismatch {
            name: uniform_struct_name,
            expected,
            actual: layout.byte_size,
        });
    }
    let _ = cross_compile_wgsl(name, source, ShaderTargetBackend::Spirv)?;
    let _ = cross_compile_wgsl(name, source, ShaderTargetBackend::Msl)?;
    let emitted = cross_compile_wgsl(name, source, ShaderTargetBackend::Wgsl)?;
    if let CompiledShaderArtifact::Wgsl(text) = emitted {
        let _ = validate_and_reflect_wgsl(name, &text)?;
    }
    Ok((report, layout.byte_size))
}

/// Validates and cross-compiles both DLSS 5 WGSL compute shaders via `naga 30.0.2`
/// to WGSL, SPIR-V, and MSL while enforcing 64-byte / 16-byte-aligned uniforms.
pub fn validate_dlss5_shaders() -> Result<Dlss5ShaderSuiteReport, Dlss5ShaderError> {
    let (radiance_report, radiance_uniform_bytes) = verify_one_dlss5_shader(
        "dlss5_3d_guided_neural_radiance",
        DLSS5_NEURAL_RADIANCE_WGSL,
        "Dlss5NeuralRadianceUniforms",
    )?;
    let (ray_recon_report, ray_recon_uniform_bytes) = verify_one_dlss5_shader(
        "dlss5_neural_ray_reconstruction",
        DLSS5_NEURAL_RAY_RECON_WGSL,
        "Dlss5RayReconUniforms",
    )?;

    Ok(Dlss5ShaderSuiteReport {
        radiance_report,
        ray_recon_report,
        radiance_uniform_bytes,
        ray_recon_uniform_bytes,
        spirv_verified: true,
        msl_verified: true,
        wgsl_roundtrip_verified: true,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_dlss5_uniform_sizes_and_alignment_exact() {
        let rad_bytes = core::mem::size_of::<Dlss5NeuralRadianceUniforms>() as u32;
        let recon_bytes = core::mem::size_of::<Dlss5RayReconUniforms>() as u32;
        assert!(rad_bytes == DLSS5_UNIFORM_BYTES as u32);
        assert!(recon_bytes == DLSS5_UNIFORM_BYTES as u32);
        assert!(verify_uniform_16_byte_alignment(rad_bytes));
        assert!(verify_uniform_16_byte_alignment(recon_bytes));

        let class_id: u32 = kani::any();
        assert!(is_valid_semantic_class(class_id) == (class_id < DLSS5_SEMANTIC_CLASS_COUNT));
    }

    #[kani::proof]
    fn proof_style_lock_bps_and_energy_clamp_bounds() {
        let bps: u32 = kani::any();
        let forbid_halving: u32 = kani::any();
        let tiles: u32 = kani::any();
        let width: u32 = kani::any();
        let height: u32 = kani::any();

        assert!(style_lock_blend_bps_valid(bps) == (bps <= DLSS5_MAX_STYLE_LOCK_BPS));
        assert!(clamp_energy_bps(bps) <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(spatial_halving_policy_valid(forbid_halving) == (forbid_halving == 1));

        let rad = Dlss5NeuralRadianceUniforms {
            width,
            height,
            style_lock_bps: bps,
            num_fast_weight_tiles: tiles,
            ..Dlss5NeuralRadianceUniforms::default()
        };
        let res = validate_dlss5_radiance_uniforms(&rad);
        if width == 0
            || height == 0
            || width > DLSS5_MAX_VIEWPORT_DIM
            || height > DLSS5_MAX_VIEWPORT_DIM
            || bps > DLSS5_MAX_STYLE_LOCK_BPS
            || tiles == 0
            || tiles > DLSS5_MAX_FAST_WEIGHT_TILES
            || !tiles.is_multiple_of(DLSS5_FAST_WEIGHT_TILE_ALIGN)
        {
            assert!(res.is_err());
        } else {
            assert!(res.is_ok());
        }
    }
}
