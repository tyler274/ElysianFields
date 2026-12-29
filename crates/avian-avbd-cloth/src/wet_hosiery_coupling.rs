//! Wetness-coupled hosiery skindentation, garter-strap tension creep,
//! skin-clinging friction, and soft-tissue jiggle damping bridge.
//!
//! Consumes `bevy_weather_core::CharacterWetnessState` (zero-Bevy default
//! features) to drive physically bounded updates into `avian-avbd-cloth`.

use bevy_weather_core::CharacterWetnessState;
use serde::{Deserialize, Serialize};

use crate::garter_strap::SkindentationContactBuffer;

/// Number of zero-escape `#[cfg(kani)]` harnesses in this module.
pub const WET_HOSIERY_KANI_HARNESS_COUNT: usize = 3;

#[inline]
fn clamp_finite(value: f32, lo: f32, hi: f32) -> f32 {
    if value.is_nan() {
        lo
    } else if value >= hi {
        hi
    } else if value <= lo {
        lo
    } else {
        value
    }
}

/// Tunable physical coupling constants mapping wetness onto cloth/garter/skindentation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetHosieryCouplingParams {
    /// Fractional fabric mass increase at full saturation (`[0.0, 2.0]`, default `0.45`).
    pub max_fabric_mass_gain: f32,
    /// Baseline dry jiggle damping ratio (`>= 0.05`).
    pub base_jiggle_damping: f32,
    /// Additional damping added at full saturation to calm wet heavy bounce.
    pub max_wet_damping_add: f32,
    /// Baseline dry skin-to-fabric Coulomb friction coefficient.
    pub base_skin_friction: f32,
    /// Additional clinging friction from capillary water film between skin and hosiery.
    pub wet_skin_cling_friction_gain: f32,
    /// Dry garter-strap nominal tension in Newtons.
    pub base_garter_tension_n: f32,
    /// Hard upper ceiling enforced on garter-strap tension in Newtons.
    pub garter_tension_ceiling_n: f32,
    /// Maximum fractional elastic modulus softening (creep) when soaked (`[0.0, 0.5]`).
    pub max_wet_elastic_creep: f32,
    /// Baseline dry skindentation depth in meters.
    pub base_skindent_depth_m: f32,
    /// Hard upper clamp on skindentation depth in meters.
    pub max_skindent_depth_m: f32,
}

impl Default for WetHosieryCouplingParams {
    fn default() -> Self {
        Self {
            max_fabric_mass_gain: 0.45,
            base_jiggle_damping: 0.28,
            max_wet_damping_add: 0.42,
            base_skin_friction: 0.35,
            wet_skin_cling_friction_gain: 0.58,
            base_garter_tension_n: 4.5,
            garter_tension_ceiling_n: 18.0,
            max_wet_elastic_creep: 0.22,
            base_skindent_depth_m: 0.0018,
            max_skindent_depth_m: 0.0045,
        }
    }
}

/// Instantaneous coupled hosiery/garter/jiggle physics response derived from wetness.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetHosieryCouplingState {
    /// Effective saturated garment mass in kg (`>= dry_mass_kg`).
    pub effective_mass_kg: f32,
    /// Normalized saturation across stocking/garment zones (`[0.0, 1.0]`).
    pub stocking_saturation: f32,
    /// Effective jiggle damping ratio (higher when soaked to dampen bounce).
    pub jiggle_damping: f32,
    /// Wet skin-clinging friction coefficient.
    pub skin_friction: f32,
    /// Relative elastic modulus scale (`[0.5, 1.0]`, decreases under wet creep).
    pub garter_elastic_modulus_scale: f32,
    /// Effective garter-strap tension in Newtons (`[0.0, garter_tension_ceiling_n]`).
    pub garter_tension_n: f32,
    /// Effective clamped skindentation depth in meters (`[0.0, max_skindent_depth_m]`).
    pub skindent_depth_m: f32,
}

/// Pure scalar helper for wet effective mass (`>= dry_mass_kg`, strictly positive and finite).
#[must_use]
pub fn compute_wet_effective_mass_kg(dry_mass_kg: f32, saturation: f32, max_mass_gain: f32) -> f32 {
    let base = clamp_finite(dry_mass_kg, 0.001, 100.0);
    let sat = clamp_finite(saturation, 0.0, 1.0);
    let gain = clamp_finite(max_mass_gain, 0.0, 2.0);
    let wet = base * (1.0 + sat * gain);
    clamp_finite(wet, base, 300.0)
}

/// Pure scalar helper for wet jiggle damping (`>= base_damping`, strictly positive and bounded).
#[must_use]
pub fn compute_wet_jiggle_damping(
    base_damping: f32,
    saturation: f32,
    max_wet_damping_add: f32,
) -> f32 {
    let base = clamp_finite(base_damping, 0.05, 4.0);
    let sat = clamp_finite(saturation, 0.0, 1.0);
    let add = clamp_finite(max_wet_damping_add, 0.0, 4.0);
    clamp_finite(base + sat * add, base, 8.0)
}

/// Pure scalar helper for garter-strap tension strictly capped at `ceiling_n`.
#[must_use]
pub fn compute_garter_tension_n(
    base_tension_n: f32,
    load_factor: f32,
    saturation: f32,
    ceiling_n: f32,
) -> f32 {
    let ceil = clamp_finite(ceiling_n, 0.5, 50.0);
    let base = clamp_finite(base_tension_n, 0.0, ceil);
    let load = clamp_finite(load_factor, 0.0, 5.0);
    let sat = clamp_finite(saturation, 0.0, 1.0);
    // Wet fabric adds downward weight load while elastic creep softens peak stiffness.
    let raw = base * (1.0 + 0.35 * load + 0.45 * sat * (0.65 + 0.35 * load));
    clamp_finite(raw, 0.0, ceil)
}

/// Pure scalar helper for clamped skindentation depth in meters.
#[must_use]
pub fn compute_skindentation_depth_m(
    base_depth_m: f32,
    saturation: f32,
    garter_tension_n: f32,
    tension_ceiling_n: f32,
    max_depth_m: f32,
) -> f32 {
    let max_d = clamp_finite(max_depth_m, 0.0005, 0.02);
    let base = clamp_finite(base_depth_m, 0.0, max_d);
    let sat = clamp_finite(saturation, 0.0, 1.0);
    let ceil = clamp_finite(tension_ceiling_n, 0.5, 50.0);
    let tension_norm = clamp_finite(garter_tension_n / ceil, 0.0, 1.0);
    let raw = base * (0.55 + 0.85 * tension_norm) + sat * max_d * 0.25;
    clamp_finite(raw, 0.0, max_d)
}

/// Evaluates the full coupled hosiery/garter/skindentation state from `CharacterWetnessState`.
#[must_use]
pub fn compute_wet_hosiery_response(
    wetness: &CharacterWetnessState,
    dry_mass_kg: f32,
    load_factor: f32,
    params: &WetHosieryCouplingParams,
) -> WetHosieryCouplingState {
    let w = wetness.sanitized();
    let stocking_saturation = clamp_finite(
        0.45 * w.skirt_hem_wetness + 0.35 * w.bodice_wicking_level + 0.20 * w.ground_puddle_wetness,
        0.0,
        1.0,
    );
    let effective_mass_kg = compute_wet_effective_mass_kg(
        dry_mass_kg,
        stocking_saturation,
        params.max_fabric_mass_gain,
    );
    let jiggle_damping = compute_wet_jiggle_damping(
        params.base_jiggle_damping,
        stocking_saturation,
        params.max_wet_damping_add,
    );
    let skin_friction = clamp_finite(
        clamp_finite(params.base_skin_friction, 0.0, 4.0)
            + stocking_saturation * clamp_finite(params.wet_skin_cling_friction_gain, 0.0, 4.0),
        0.0,
        8.0,
    );
    let max_creep = clamp_finite(params.max_wet_elastic_creep, 0.0, 0.5);
    let garter_elastic_modulus_scale =
        clamp_finite(1.0 - stocking_saturation * max_creep, 0.5, 1.0);
    let garter_tension_n = compute_garter_tension_n(
        params.base_garter_tension_n,
        load_factor,
        stocking_saturation,
        params.garter_tension_ceiling_n,
    );
    let skindent_depth_m = compute_skindentation_depth_m(
        params.base_skindent_depth_m,
        stocking_saturation,
        garter_tension_n,
        params.garter_tension_ceiling_n,
        params.max_skindent_depth_m,
    );

    WetHosieryCouplingState {
        effective_mass_kg,
        stocking_saturation,
        jiggle_damping,
        skin_friction,
        garter_elastic_modulus_scale,
        garter_tension_n,
        skindent_depth_m,
    }
}

/// Applies the coupled wet skindentation ceiling and tension boost onto a contact buffer.
pub fn apply_wet_skindentation_scale(
    buffer: &mut SkindentationContactBuffer,
    response: &WetHosieryCouplingState,
    params: &WetHosieryCouplingParams,
) {
    let max_d = clamp_finite(params.max_skindent_depth_m, 0.0005, 0.02);
    let base = clamp_finite(params.base_skindent_depth_m, 1.0e-5, max_d);
    let ratio = clamp_finite(response.skindent_depth_m / base, 0.25, 4.0);
    let mut peak_pressure = 0.0_f32;
    let mut max_trough = 0.0_f32;
    let mut max_bulge = 0.0_f32;
    let mut sum_bulge = 0.0_f32;
    let mut sum_trough = 0.0_f32;
    for v in &mut buffer.vertices {
        let next_trough = clamp_finite(v.trough_depth * ratio, 0.0, max_d);
        let next_bulge = clamp_finite(v.bulge_weight * ratio, 0.0, max_d);
        v.trough_depth = next_trough;
        v.bulge_weight = next_bulge;
        v.pressure = clamp_finite(v.pressure * ratio.min(2.0), 0.0, 1.0);
        peak_pressure = peak_pressure.max(v.pressure);
        max_trough = max_trough.max(next_trough);
        max_bulge = max_bulge.max(next_bulge);
        sum_bulge += next_bulge;
        sum_trough += next_trough;
    }
    buffer.peak_pressure = peak_pressure;
    buffer.max_trough_depth = max_trough;
    buffer.max_bulge_weight = max_bulge;
    buffer.net_volume_delta_estimate = sum_bulge - sum_trough;
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: wet effective mass and jiggle damping are strictly positive and monotonic.
    #[kani::proof]
    fn proof_wet_mass_and_damping_always_positive_and_monotonic() {
        let dry_mass = f32::from_bits(kani::any());
        let sat_lo = f32::from_bits(kani::any());
        let gain = f32::from_bits(kani::any());
        let m_dry = compute_wet_effective_mass_kg(dry_mass, 0.0, gain);
        let m_wet = compute_wet_effective_mass_kg(dry_mass, sat_lo, gain);
        assert!(m_dry.is_finite() && m_dry >= 0.001);
        assert!(m_wet.is_finite() && m_wet >= m_dry);

        let base_damp = f32::from_bits(kani::any());
        let damp_add = f32::from_bits(kani::any());
        let d_dry = compute_wet_jiggle_damping(base_damp, 0.0, damp_add);
        let d_wet = compute_wet_jiggle_damping(base_damp, sat_lo, damp_add);
        assert!(d_dry.is_finite() && d_dry >= 0.05);
        assert!(d_wet.is_finite() && d_wet >= d_dry);
    }

    /// Zero-escape proof: garter-strap tension always stays inside `[0.0, ceiling_n]`.
    #[kani::proof]
    fn proof_garter_tension_respects_ceiling_all_inputs() {
        let base_t = f32::from_bits(kani::any());
        let load = f32::from_bits(kani::any());
        let sat = f32::from_bits(kani::any());
        let ceil = f32::from_bits(kani::any());
        let safe_ceil = clamp_finite(ceil, 0.5, 50.0);
        let tension = compute_garter_tension_n(base_t, load, sat, ceil);
        assert!(tension.is_finite());
        assert!(tension >= 0.0 && tension <= safe_ceil);
    }

    /// Zero-escape proof: skindentation depth always stays clamped inside `[0.0, max_depth_m]`.
    #[kani::proof]
    fn proof_skindentation_depth_always_clamped() {
        let base_d = f32::from_bits(kani::any());
        let sat = f32::from_bits(kani::any());
        let t = f32::from_bits(kani::any());
        let ceil = f32::from_bits(kani::any());
        let max_d = f32::from_bits(kani::any());
        let safe_max = clamp_finite(max_d, 0.0005, 0.02);
        let depth = compute_skindentation_depth_m(base_d, sat, t, ceil, max_d);
        assert!(depth.is_finite());
        assert!(depth >= 0.0 && depth <= safe_max);
    }
}
