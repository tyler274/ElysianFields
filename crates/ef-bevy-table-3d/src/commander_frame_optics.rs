//! Real-time rain wetness sheen, storm lightning flash peak decay, and GemCAD
//! cut refraction rim tint uniforms for commander 3D card frames.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, strictly finite (zero
//! `NaN`/`Inf`), zero external crate churn, and strictly pure ASCII.

use serde::{Deserialize, Serialize};

use crate::gemcut_bridge::clamp_emissive_preserving_hue;
use crate::live_material_bridge::{
    BRIDGE_MAX_DISPERSION, BRIDGE_MAX_HDR_EMISSIVE, BRIDGE_MAX_IOR, BRIDGE_MIN_IOR,
};
use crate::weather_gem_bridge::{
    TABLETOP_DRY_ROUGHNESS_BASELINE, TABLETOP_REDUCED_MOTION_FLASH_CAP,
    TABLETOP_WET_ROUGHNESS_FLOOR, TabletopAtmosphereFxDescriptor,
};

/// Minimum allowed clearcoat wetness sheen weight.
pub const FRAME_MIN_CLEARCOAT: f32 = 0.0;
/// Maximum allowed clearcoat wetness sheen weight.
pub const FRAME_MAX_CLEARCOAT: f32 = 1.0;
/// Minimum wet frame perceptual roughness floor.
pub const FRAME_MIN_ROUGHNESS: f32 = TABLETOP_WET_ROUGHNESS_FLOOR;
/// Maximum dry frame perceptual roughness baseline.
pub const FRAME_MAX_ROUGHNESS: f32 = TABLETOP_DRY_ROUGHNESS_BASELINE;
/// Exponential per-second decay rate for storm lightning flash peaks.
pub const FRAME_STORM_FLASH_DECAY_RATE: f32 = 6.5;
/// Maximum accepted step delta in seconds for flash decay integration.
pub const FRAME_MAX_DECAY_DT_SECS: f32 = 0.25;
/// Maximum multiplier applied to the GemCAD refraction rim tint.
pub const FRAME_MAX_REFRACTION_RIM_GAIN: f32 = 1.35;
/// Minimum dielectric index of refraction.
pub const FRAME_MIN_IOR: f32 = BRIDGE_MIN_IOR;
/// Maximum dielectric index of refraction.
pub const FRAME_MAX_IOR: f32 = BRIDGE_MAX_IOR;

/// Cool sapphire-prism spectral shift target mixed proportionally with dispersion.
const PRISM_COOL_SHIFT_RGB: [f32; 3] = [0.62, 0.84, 1.0];

/// Raw inputs driving real-time commander 3D card frame optics modulation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CommanderFrameOpticsInput {
    /// Accumulated rain/storm wetness (`0.0..=1.0`).
    pub rain_wetness: f32,
    /// Instantaneous storm lightning flash impulse (`0.0..=1.0`).
    pub storm_flash_impulse: f32,
    /// GemCAD dielectric index of refraction (`1.0..=2.5`).
    pub gem_ior: f32,
    /// GemCAD Abbe-scale dispersion (`0.0..=0.25`).
    pub gem_dispersion: f32,
    /// GemCAD white-light brilliance (`0.0..=1.0`).
    pub gem_brilliance: f32,
    /// Base linear RGB rim color (`0.0..=1.0`).
    pub base_rim_rgb: [f32; 3],
    /// Enables hue-preserving WebGL2-safe LDR clamping (`<= 1.0`).
    pub ldr_safe: bool,
    /// Enforces instant reduced-motion settling and flash capping.
    pub reduced_motion: bool,
}

impl Default for CommanderFrameOpticsInput {
    fn default() -> Self {
        Self {
            rain_wetness: 0.0,
            storm_flash_impulse: 0.0,
            gem_ior: 1.54,
            gem_dispersion: 0.018,
            gem_brilliance: 0.72,
            base_rim_rgb: [0.95, 0.78, 0.32],
            ldr_safe: cfg!(target_arch = "wasm32"),
            reduced_motion: false,
        }
    }
}

/// Sanitized, bounded, digest-sealed uniforms modulating commander 3D card frames.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CommanderFrameOpticsUniforms {
    /// Wetness sheen blend factor (`0.0..=1.0`).
    pub wetness_sheen: f32,
    /// Clearcoat reflection strength driven by rain wetness (`0.0..=1.0`).
    pub frame_clearcoat: f32,
    /// Wet-modulated perceptual roughness (`0.04..=0.65`, decreases as wetness rises).
    pub frame_roughness: f32,
    /// Decayed lightning flash peak (`0.0..=1.0`, capped under `reduced_motion`).
    pub storm_flash_peak: f32,
    /// Hue-preserving clamped refraction rim RGB (`<= 1.0` when `ldr_safe`).
    pub refraction_rim_tint: [f32; 3],
    /// Scalar refraction rim strength (`0.0..=FRAME_MAX_REFRACTION_RIM_GAIN`).
    pub refraction_rim_strength: f32,
    /// Schlick normal-incidence Fresnel reflectance `((n - 1) / (n + 1))^2`.
    pub fresnel_f0: f32,
    /// Dielectric total-internal-reflection critical angle in radians.
    pub critical_angle_rad: f32,
    /// Echoed `ldr_safe` clamp flag.
    pub ldr_safe: bool,
    /// Echoed `reduced_motion` flag.
    pub reduced_motion: bool,
    /// Deterministic 64-bit digest sealing all canonical uniform fields.
    pub digest_u64: u64,
}

impl Default for CommanderFrameOpticsUniforms {
    fn default() -> Self {
        compute_commander_frame_optics(&CommanderFrameOpticsInput::default(), 0.0, 0.0)
    }
}

fn clamp_finite(raw: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(lo, hi)
    } else {
        fallback
    }
}

fn mix_u64_bytes(state: &mut u64, bytes: &[u8]) {
    const PRIME: u64 = 0x0100_0000_01b3;
    for &b in bytes {
        *state ^= u64::from(b);
        *state = state.wrapping_mul(PRIME);
    }
}

fn mix_u64_f32(state: &mut u64, value: f32) {
    let norm = if value == 0.0 { 0.0_f32 } else { value };
    mix_u64_bytes(state, &norm.to_bits().to_le_bytes());
}

fn seal_optics_digest(u: &CommanderFrameOpticsUniforms) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    mix_u64_f32(&mut h, u.wetness_sheen);
    mix_u64_f32(&mut h, u.frame_clearcoat);
    mix_u64_f32(&mut h, u.frame_roughness);
    mix_u64_f32(&mut h, u.storm_flash_peak);
    for c in u.refraction_rim_tint {
        mix_u64_f32(&mut h, c);
    }
    mix_u64_f32(&mut h, u.refraction_rim_strength);
    mix_u64_f32(&mut h, u.fresnel_f0);
    mix_u64_f32(&mut h, u.critical_angle_rad);
    mix_u64_bytes(&mut h, &[u8::from(u.ldr_safe), u8::from(u.reduced_motion)]);
    h
}

/// Integrates one storm lightning flash decay step with strict non-finite clamping.
///
/// Under `reduced_motion`, returns the clamped impulse immediately (capped by
/// [`TABLETOP_REDUCED_MOTION_FLASH_CAP`]) with zero multi-frame strobe decay.
#[must_use]
pub fn step_storm_flash_peak(
    prev_peak: f32,
    impulse: f32,
    dt_secs: f32,
    reduced_motion: bool,
) -> f32 {
    let clamped_impulse = clamp_finite(impulse, 0.0, 1.0, 0.0);
    if reduced_motion {
        return clamped_impulse.min(TABLETOP_REDUCED_MOTION_FLASH_CAP);
    }
    let clamped_prev = clamp_finite(prev_peak, 0.0, 1.0, 0.0);
    let safe_dt = clamp_finite(dt_secs, 0.0, FRAME_MAX_DECAY_DT_SECS, 0.0);
    let decayed = (clamped_prev * (-FRAME_STORM_FLASH_DECAY_RATE * safe_dt).exp()).clamp(0.0, 1.0);
    decayed.max(clamped_impulse).clamp(0.0, 1.0)
}

/// Computes strictly finite, bounded commander 3D card frame optics uniforms.
#[must_use]
pub fn compute_commander_frame_optics(
    input: &CommanderFrameOpticsInput,
    prev_flash_peak: f32,
    dt_secs: f32,
) -> CommanderFrameOpticsUniforms {
    let wetness = clamp_finite(input.rain_wetness, 0.0, 1.0, 0.0);
    let storm_flash_peak = step_storm_flash_peak(
        prev_flash_peak,
        input.storm_flash_impulse,
        dt_secs,
        input.reduced_motion,
    );

    let frame_clearcoat =
        (wetness * 0.92 + storm_flash_peak * 0.08).clamp(FRAME_MIN_CLEARCOAT, FRAME_MAX_CLEARCOAT);
    let frame_roughness = (FRAME_MAX_ROUGHNESS * (1.0 - wetness) + FRAME_MIN_ROUGHNESS * wetness)
        .clamp(FRAME_MIN_ROUGHNESS, FRAME_MAX_ROUGHNESS);

    let ior = clamp_finite(input.gem_ior, FRAME_MIN_IOR, FRAME_MAX_IOR, 1.54);
    let dispersion = clamp_finite(input.gem_dispersion, 0.0, BRIDGE_MAX_DISPERSION, 0.0);
    let brilliance = clamp_finite(input.gem_brilliance, 0.0, 1.0, 0.0);

    let r0 = (ior - 1.0) / (ior + 1.0);
    let fresnel_f0 = (r0 * r0).clamp(0.0, 1.0);
    let critical_angle_rad = (1.0 / ior).clamp(0.0, 1.0).asin();

    let disp_norm = (dispersion / BRIDGE_MAX_DISPERSION).clamp(0.0, 1.0);
    let ior_norm = ((ior - FRAME_MIN_IOR) / (FRAME_MAX_IOR - FRAME_MIN_IOR)).clamp(0.0, 1.0);

    let rim_strength_raw =
        0.20 + 0.45 * ior_norm + 0.30 * brilliance + 0.18 * disp_norm + 0.22 * storm_flash_peak;
    let refraction_rim_strength = rim_strength_raw.clamp(0.0, FRAME_MAX_REFRACTION_RIM_GAIN);

    let base_rgb = [
        clamp_finite(input.base_rim_rgb[0], 0.0, 1.0, 0.0),
        clamp_finite(input.base_rim_rgb[1], 0.0, 1.0, 0.0),
        clamp_finite(input.base_rim_rgb[2], 0.0, 1.0, 0.0),
    ];
    let shift_weight = (disp_norm * 0.45).clamp(0.0, 0.45);
    let shifted_rim = [
        base_rgb[0] * (1.0 - shift_weight) + PRISM_COOL_SHIFT_RGB[0] * shift_weight,
        base_rgb[1] * (1.0 - shift_weight) + PRISM_COOL_SHIFT_RGB[1] * shift_weight,
        base_rgb[2] * (1.0 - shift_weight) + PRISM_COOL_SHIFT_RGB[2] * shift_weight,
    ];
    let boosted_hdr = [
        (shifted_rim[0] * refraction_rim_strength + storm_flash_peak * 0.25)
            .clamp(0.0, BRIDGE_MAX_HDR_EMISSIVE),
        (shifted_rim[1] * refraction_rim_strength + storm_flash_peak * 0.28)
            .clamp(0.0, BRIDGE_MAX_HDR_EMISSIVE),
        (shifted_rim[2] * refraction_rim_strength + storm_flash_peak * 0.35)
            .clamp(0.0, BRIDGE_MAX_HDR_EMISSIVE),
    ];
    let refraction_rim_tint = clamp_emissive_preserving_hue(boosted_hdr, input.ldr_safe);

    let mut out = CommanderFrameOpticsUniforms {
        wetness_sheen: wetness,
        frame_clearcoat,
        frame_roughness,
        storm_flash_peak,
        refraction_rim_tint,
        refraction_rim_strength,
        fresnel_f0,
        critical_angle_rad,
        ldr_safe: input.ldr_safe,
        reduced_motion: input.reduced_motion,
        digest_u64: 0,
    };
    out.digest_u64 = seal_optics_digest(&out);
    out
}

impl CommanderFrameOpticsUniforms {
    /// Projects a [`TabletopAtmosphereFxDescriptor`] plus GemCAD optical parameters
    /// directly into commander 3D card frame optics uniforms.
    #[must_use]
    pub fn from_atmosphere_and_gem(
        atmo: &TabletopAtmosphereFxDescriptor,
        gem_ior: f32,
        gem_dispersion: f32,
        gem_brilliance: f32,
        base_rim_rgb: [f32; 3],
        prev_flash_peak: f32,
        dt_secs: f32,
    ) -> Self {
        let input = CommanderFrameOpticsInput {
            rain_wetness: atmo.card_wet_coat_weight,
            storm_flash_impulse: atmo.thunder_camera_shake_amp,
            gem_ior,
            gem_dispersion,
            gem_brilliance,
            base_rim_rgb,
            ldr_safe: atmo.ldr_safe,
            reduced_motion: atmo.reduced_motion,
        };
        compute_commander_frame_optics(&input, prev_flash_peak, dt_secs)
    }

    /// Returns `true` when every field is finite and inside its canonical bounds.
    #[must_use]
    pub fn all_finite_and_bounded(&self) -> bool {
        let max_emissive = if self.ldr_safe {
            1.0 + 1.0e-6
        } else {
            BRIDGE_MAX_HDR_EMISSIVE
        };
        let rim_ok = self
            .refraction_rim_tint
            .iter()
            .all(|c| c.is_finite() && *c >= 0.0 && *c <= max_emissive);
        let motion_ok = if self.reduced_motion {
            self.storm_flash_peak <= TABLETOP_REDUCED_MOTION_FLASH_CAP
        } else {
            true
        };
        (0.0..=1.0).contains(&self.wetness_sheen)
            && (FRAME_MIN_CLEARCOAT..=FRAME_MAX_CLEARCOAT).contains(&self.frame_clearcoat)
            && (FRAME_MIN_ROUGHNESS..=FRAME_MAX_ROUGHNESS).contains(&self.frame_roughness)
            && (0.0..=1.0).contains(&self.storm_flash_peak)
            && rim_ok
            && (0.0..=FRAME_MAX_REFRACTION_RIM_GAIN).contains(&self.refraction_rim_strength)
            && (0.0..=1.0).contains(&self.fresnel_f0)
            && self.critical_angle_rad.is_finite()
            && self.critical_angle_rad >= 0.0
            && motion_ok
    }
}
