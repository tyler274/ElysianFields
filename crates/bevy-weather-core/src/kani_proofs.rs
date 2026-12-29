//! Zero-escape bounded formal verification models and Kani proof harnesses
//! for `bevy-weather-core`.
//!
//! All five `#[kani::proof]` harnesses construct bounded symbolic inputs via
//! integer-to-float scaling and explicit clamping, avoiding unconstrained
//! solver loops or escape primitives.

use crate::lightning::{
    LightningFlashSample, LightningMotionMode, REDUCED_MOTION_MAX_FLASH_DELTA,
    REDUCED_MOTION_MAX_FLASH_LEVEL, evaluate_flash_envelope, thunder_delay_seconds,
};
use crate::wetness_ode::{
    CharacterWetnessState, WetnessOdeParams, conservative_flux_transfer, effective_rain_intake,
};

/// Total number of `#[kani::proof]` harnesses declared in this module.
pub const WEATHER_CORE_KANI_HARNESS_COUNT: usize = 5;

/// Model 1 helper: steps a wetness state with sanitized inputs and checks `[0.0, 1.0]` bounds.
#[must_use]
pub fn model_wetness_ode_step_bounded(
    initial: CharacterWetnessState,
    dt_s: f32,
    rain_intensity: f32,
    sky_occlusion: f32,
    drying_rate: f32,
) -> bool {
    let mut state = initial.with_shelter(sky_occlusion);
    let params = WetnessOdeParams::default();
    state.step_single_dt(dt_s, rain_intensity, drying_rate, &params);
    state.is_finite_and_bounded()
}

/// Model 2 helper: verifies `upper_chest -> cleavage_channel -> bodice_wicking`
/// flux non-negativity, `[0.0, 1.0]` bounds, and total moisture conservation.
#[must_use]
pub fn model_anatomical_flux_conservation(
    upper_chest: f32,
    cleavage: f32,
    bodice: f32,
    rate: f32,
    dt_s: f32,
) -> bool {
    let u0 = if upper_chest.is_finite() {
        upper_chest.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let c0 = if cleavage.is_finite() {
        cleavage.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let b0 = if bodice.is_finite() {
        bodice.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let total_before = u0 + c0 + b0;

    let (u1, c1, f1) = conservative_flux_transfer(u0, c0, rate, dt_s);
    let (c2, b1, f2) = conservative_flux_transfer(c1, b0, rate, dt_s);
    let total_after = u1 + c2 + b1;

    let non_negative = f1 >= 0.0 && f2 >= 0.0 && u1 >= 0.0 && c2 >= 0.0 && b1 >= 0.0;
    let bounded = u1 <= 1.0 && c2 <= 1.0 && b1 <= 1.0;
    let finite = total_before.is_finite() && total_after.is_finite();
    let conserved = (total_after - total_before).abs() <= 1.0e-5;
    non_negative && bounded && finite && conserved
}

/// Model 3 helper: higher `sky_occlusion` always yields `<=` rain intake.
#[must_use]
pub fn model_shelter_occlusion_monotone(rain_intensity: f32, occ_a: f32, occ_b: f32) -> bool {
    let a = if occ_a.is_finite() {
        occ_a.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let b = if occ_b.is_finite() {
        occ_b.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let intake_lo = effective_rain_intake(rain_intensity, lo);
    let intake_hi = effective_rain_intake(rain_intensity, hi);
    intake_lo.is_finite() && intake_hi.is_finite() && intake_hi <= intake_lo
}

/// Model 4 helper: evaluates `ReducedMotion` lightning flash sample and validates caps.
#[must_use]
pub fn model_reduced_motion_flash_respects_caps(
    age_s: f32,
    prev_intensity: f32,
    strike_strength: f32,
) -> (LightningFlashSample, bool) {
    let prev = if prev_intensity.is_finite() {
        prev_intensity.clamp(0.0, REDUCED_MOTION_MAX_FLASH_LEVEL)
    } else {
        0.0
    };
    let sample = evaluate_flash_envelope(
        age_s,
        prev,
        LightningMotionMode::ReducedMotion,
        strike_strength,
    );
    let actual_delta = (sample.normalized_intensity - prev).abs();
    let ok = sample.normalized_intensity.is_finite()
        && sample.normalized_intensity >= 0.0
        && sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-6
        && actual_delta <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6
        && sample.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6;
    (sample, ok)
}

/// Model 5 helper: verifies `343 m/s` thunder delay is finite, non-negative, and monotone.
#[must_use]
pub fn model_thunder_delay_monotone(dist_a: f32, dist_b: f32) -> bool {
    let a = if dist_a.is_finite() {
        dist_a.clamp(0.0, 50_000.0)
    } else {
        0.0
    };
    let b = if dist_b.is_finite() {
        dist_b.clamp(0.0, 50_000.0)
    } else {
        0.0
    };
    let (near, far) = if a <= b { (a, b) } else { (b, a) };
    let d_near = thunder_delay_seconds(near);
    let d_far = thunder_delay_seconds(far);
    d_near.is_finite() && d_far.is_finite() && d_near >= 0.0 && d_near <= d_far
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn unit_f32_from_u8(v: u8) -> f32 {
        (v as f32) / 255.0
    }

    #[kani::proof]
    fn proof_wetness_ode_bounded_and_finite() {
        let dt_raw: u8 = kani::any();
        let rain_raw: u8 = kani::any();
        let occ_raw: u8 = kani::any();
        let dry_raw: u8 = kani::any();
        let sh_raw: u8 = kani::any();
        let ch_raw: u8 = kani::any();
        let clav_raw: u8 = kani::any();
        let clv_raw: u8 = kani::any();
        let bod_raw: u8 = kani::any();

        let initial = CharacterWetnessState {
            sky_occlusion: unit_f32_from_u8(occ_raw),
            face_exposure_mask: 0.25,
            face_wetness: unit_f32_from_u8(sh_raw),
            shoulder_wetness: unit_f32_from_u8(sh_raw),
            upper_chest_wetness: unit_f32_from_u8(ch_raw),
            clavicle_pool: unit_f32_from_u8(clav_raw),
            cleavage_channel_flux: unit_f32_from_u8(clv_raw),
            bodice_wicking_level: unit_f32_from_u8(bod_raw),
            skirt_hem_wetness: unit_f32_from_u8(bod_raw),
            ground_puddle_wetness: unit_f32_from_u8(rain_raw),
        };
        let dt = (dt_raw as f32) * 0.002;
        let rain = unit_f32_from_u8(rain_raw);
        let occ = unit_f32_from_u8(occ_raw);
        let dry = (dry_raw as f32) * 0.015;

        assert!(model_wetness_ode_step_bounded(initial, dt, rain, occ, dry));
    }

    #[kani::proof]
    fn proof_anatomical_flux_non_negative_and_conserving() {
        let u_raw: u8 = kani::any();
        let c_raw: u8 = kani::any();
        let b_raw: u8 = kani::any();
        let r_raw: u8 = kani::any();
        let dt_raw: u8 = kani::any();

        let u = unit_f32_from_u8(u_raw);
        let c = unit_f32_from_u8(c_raw);
        let b = unit_f32_from_u8(b_raw);
        let rate = (r_raw as f32) * 0.01;
        let dt = (dt_raw as f32) * 0.001;

        assert!(model_anatomical_flux_conservation(u, c, b, rate, dt));
    }

    #[kani::proof]
    fn proof_shelter_occlusion_monotonicity() {
        let rain_raw: u8 = kani::any();
        let occ_a_raw: u8 = kani::any();
        let occ_b_raw: u8 = kani::any();

        let rain = unit_f32_from_u8(rain_raw);
        let occ_a = unit_f32_from_u8(occ_a_raw);
        let occ_b = unit_f32_from_u8(occ_b_raw);

        assert!(model_shelter_occlusion_monotone(rain, occ_a, occ_b));
    }

    #[kani::proof]
    fn proof_reduced_motion_flash_delta_cap() {
        let age_raw: u8 = kani::any();
        let prev_raw: u8 = kani::any();
        let strength_raw: u8 = kani::any();

        let age = (age_raw as f32) * 0.003;
        let prev = unit_f32_from_u8(prev_raw) * REDUCED_MOTION_MAX_FLASH_LEVEL;
        let strength = unit_f32_from_u8(strength_raw);

        let (_sample, ok) = model_reduced_motion_flash_respects_caps(age, prev, strength);
        assert!(ok);
    }

    #[kani::proof]
    fn proof_thunder_delay_monotonic_and_finite() {
        let near_raw: u16 = kani::any();
        let far_raw: u16 = kani::any();

        let dist_a = (near_raw as f32) * 0.5;
        let dist_b = (far_raw as f32) * 0.5;

        assert!(model_thunder_delay_monotone(dist_a, dist_b));
    }
}
