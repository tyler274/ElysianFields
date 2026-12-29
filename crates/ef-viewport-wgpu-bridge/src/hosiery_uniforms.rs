//! 16-byte-aligned shader parameter blocks for the anisotropic stockings, tights,
//! fishnets, and lace rendering pass.

use ef_render_viewport_plan::{
    HosieryPassSpec, HosieryWeaveKind, PlatformRenderTarget, compute_anti_moire_mip_bias_ev,
    required_moire_filter_floor, validate_hosiery_spec,
};
use serde::{Deserialize, Serialize};

use crate::BridgeError;

/// Exact byte size of [`HosieryUniformBlock`] (3 x 16-byte uniform vectors).
pub const HOSIERY_UNIFORM_BLOCK_SIZE: usize = 48;

/// Deterministic `#[repr(C)]` 16-byte-aligned uniform parameter block consumed by
/// stockings, microfiber tights, diamond fishnets, and lace shaders.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HosieryUniformBlock {
    /// Linear fiber mass density (denier).
    pub denier: f32,
    /// Anisotropic highlight elongation ratio in `[0.0, 1.0]`.
    pub anisotropic_ratio: f32,
    /// Effective anti-moire band-limiting filter strength in `[0.0, 1.0]`.
    pub moire_filter_strength: f32,
    /// Positive texture mip-bias in EV stops suppressing Nyquist aliasing.
    pub mip_bias_ev: f32,
    /// Dielectric Fresnel F0 reflectance budget.
    pub fresnel_f0: f32,
    /// Encoded [`HosieryWeaveKind`] mode discriminant (`0..=3`).
    pub weave_mode_u32: u32,
    /// Linear RGB skin transmission tint applied behind the knit.
    pub transmission_rgb: [f32; 3],
    /// Explicit padding slot keeping trailing alignment explicit and zeroed.
    pub pad: u32,
    /// Trailing 8-byte padding bringing total struct size to a multiple of 16 bytes (48 bytes).
    pub pad_align: [u32; 2],
}

const _: () = assert!(std::mem::size_of::<HosieryUniformBlock>() == HOSIERY_UNIFORM_BLOCK_SIZE);
const _: () = assert!(std::mem::size_of::<HosieryUniformBlock>().is_multiple_of(16));

impl HosieryUniformBlock {
    /// Serialize all fields in deterministic little-endian layout with zero uninitialized bytes.
    #[must_use]
    pub fn as_bytes(&self) -> [u8; HOSIERY_UNIFORM_BLOCK_SIZE] {
        let mut out = [0_u8; HOSIERY_UNIFORM_BLOCK_SIZE];
        out[0..4].copy_from_slice(&self.denier.to_le_bytes());
        out[4..8].copy_from_slice(&self.anisotropic_ratio.to_le_bytes());
        out[8..12].copy_from_slice(&self.moire_filter_strength.to_le_bytes());
        out[12..16].copy_from_slice(&self.mip_bias_ev.to_le_bytes());
        out[16..20].copy_from_slice(&self.fresnel_f0.to_le_bytes());
        out[20..24].copy_from_slice(&self.weave_mode_u32.to_le_bytes());
        out[24..28].copy_from_slice(&self.transmission_rgb[0].to_le_bytes());
        out[28..32].copy_from_slice(&self.transmission_rgb[1].to_le_bytes());
        out[32..36].copy_from_slice(&self.transmission_rgb[2].to_le_bytes());
        out[36..40].copy_from_slice(&self.pad.to_le_bytes());
        out[40..44].copy_from_slice(&self.pad_align[0].to_le_bytes());
        out[44..48].copy_from_slice(&self.pad_align[1].to_le_bytes());
        out
    }
}

/// Map a [`HosieryWeaveKind`] to its stable shader mode discriminant.
#[must_use]
pub const fn weave_mode_id(weave_kind: HosieryWeaveKind) -> u32 {
    match weave_kind {
        HosieryWeaveKind::SheerNylonDenier20 => 0,
        HosieryWeaveKind::OpaqueMicrofiber => 1,
        HosieryWeaveKind::DiamondFishnet => 2,
        HosieryWeaveKind::LaceTrim => 3,
    }
}

/// Validate `spec` and pack a 16-byte-aligned [`HosieryUniformBlock`] adjusted for the
/// projected lattice coverage `distance_coverage_px`.
pub fn build_hosiery_uniform_block(
    spec: &HosieryPassSpec,
    distance_coverage_px: f32,
) -> Result<HosieryUniformBlock, BridgeError> {
    if !distance_coverage_px.is_finite() || distance_coverage_px <= 0.0 {
        return Err(BridgeError::InvalidCoveragePx(distance_coverage_px));
    }

    validate_hosiery_spec(spec, PlatformRenderTarget::DesktopHardwareRt)?;

    let distance_floor = required_moire_filter_floor(spec.weave_kind, distance_coverage_px);
    let moire_filter_strength = spec
        .moire_filter_strength
        .max(distance_floor)
        .clamp(0.0, 1.0);
    let mip_bias_ev = compute_anti_moire_mip_bias_ev(spec.weave_kind, distance_coverage_px, 1);

    let block = HosieryUniformBlock {
        denier: spec.denier,
        anisotropic_ratio: spec.anisotropic_ratio,
        moire_filter_strength,
        mip_bias_ev,
        fresnel_f0: spec.energy_conserving_fresnel,
        weave_mode_u32: weave_mode_id(spec.weave_kind),
        transmission_rgb: spec.skin_transmission_tint,
        pad: 0,
        pad_align: [0, 0],
    };

    if !block.denier.is_finite()
        || !block.anisotropic_ratio.is_finite()
        || !block.mip_bias_ev.is_finite()
        || !block.moire_filter_strength.is_finite()
        || !block.fresnel_f0.is_finite()
        || !block.transmission_rgb.iter().all(|c| c.is_finite())
    {
        return Err(BridgeError::InvalidHosieryUniform(
            "uniform block fields must be finite",
        ));
    }

    Ok(block)
}
