//! Bounded zero-escape Kani formal-verification harnesses for `bevy-raytraced-audio`.
//!
//! All five proofs construct bounded symbolic inputs directly via integer-to-float
//! scaling and clamping with zero escape primitives.
//!
//! Proved invariants:
//! 1. 3-band energy conservation (`transmission + reflection <= 1.0`, finite in `[0.0, 1.0]`).
//! 2. Eyring/Sabine `rt60_s` is strictly positive, finite, and bounded in `[0.05, 12.0]`.
//! 3. `outdoor_factor` stays finite and bounded in `[0.0, 1.0]`.
//! 4. Propagation delay (`dist / 343.0`) and distance rolloff are monotonic and free of `NaN`/`Inf`.
//! 5. Occlusion muffling cutoff is monotonically non-increasing with wall transmission loss.

use crate::material::{AcousticBands, conserve_energy_band};
use crate::tracer::{
    MAX_MUFFLE_CUTOFF_HZ, MAX_RT60_S, MIN_MUFFLE_CUTOFF_HZ, MIN_RT60_S, compute_distance_gain,
    compute_eyring_rt60_band, compute_muffle_cutoff_from_loss, compute_outdoor_factor,
    compute_propagation_delay_s,
};

/// Total number of `#[kani::proof]` harnesses declared in this module.
pub const RAYTRACED_AUDIO_KANI_HARNESS_COUNT: usize = 5;

/// Evaluates the 3-band energy conservation invariant on raw `(abs, trans)` triplets.
#[must_use]
pub fn check_energy_conservation_3band(
    absorption: [f32; 3],
    transmission: [f32; 3],
) -> (AcousticBands, AcousticBands, AcousticBands, bool) {
    let (a0, r0, t0) = conserve_energy_band(absorption[0], transmission[0]);
    let (a1, r1, t1) = conserve_energy_band(absorption[1], transmission[1]);
    let (a2, r2, t2) = conserve_energy_band(absorption[2], transmission[2]);
    let ok = band_ok(a0, r0, t0) && band_ok(a1, r1, t1) && band_ok(a2, r2, t2);
    (
        AcousticBands::new(a0, a1, a2),
        AcousticBands::new(r0, r1, r2),
        AcousticBands::new(t0, t1, t2),
        ok,
    )
}

fn band_ok(a: f32, r: f32, t: f32) -> bool {
    a.is_finite()
        && r.is_finite()
        && t.is_finite()
        && (0.0..=1.0).contains(&a)
        && (0.0..=1.0).contains(&r)
        && (0.0..=1.0).contains(&t)
        && t + r <= 1.0 + 1.0e-5
        && a + r + t <= 1.0 + 1.0e-5
}

/// Evaluates bounded Eyring/Sabine RT60 validity for a single band.
#[must_use]
pub fn check_rt60_bounds(volume_m3: f32, surface_area_m2: f32, avg_absorption: f32) -> (f32, bool) {
    let rt60 = compute_eyring_rt60_band(volume_m3, surface_area_m2, avg_absorption);
    let ok = (MIN_RT60_S..=MAX_RT60_S).contains(&rt60);
    (rt60, ok)
}

/// Evaluates `outdoor_factor` finiteness and `[0.0, 1.0]` range.
#[must_use]
pub fn check_outdoor_factor_bounds(miss_count: usize, total_rays: usize) -> (f32, bool) {
    let factor = compute_outdoor_factor(miss_count, total_rays);
    let ok = factor.is_finite() && (0.0..=1.0).contains(&factor);
    (factor, ok)
}

/// Evaluates propagation delay and distance rolloff monotonicity across `d_lo <= d_hi`.
#[must_use]
pub fn check_propagation_monotonicity(d_lo: f32, d_hi: f32, ref_dist: f32) -> bool {
    let delay_lo = compute_propagation_delay_s(d_lo);
    let delay_hi = compute_propagation_delay_s(d_hi);
    let gain_lo = compute_distance_gain(d_lo, ref_dist);
    let gain_hi = compute_distance_gain(d_hi, ref_dist);

    delay_lo.is_finite()
        && delay_hi.is_finite()
        && gain_lo.is_finite()
        && gain_hi.is_finite()
        && delay_lo >= 0.0
        && delay_hi >= delay_lo
        && (0.0..=1.0).contains(&gain_lo)
        && (0.0..=1.0).contains(&gain_hi)
        && gain_hi <= gain_lo + 1.0e-6
}

/// Evaluates muffling cutoff monotonicity across `loss_lo <= loss_hi`.
#[must_use]
pub fn check_muffle_cutoff_monotonicity(loss_lo: f32, loss_hi: f32) -> bool {
    let cut_lo = compute_muffle_cutoff_from_loss(loss_lo);
    let cut_hi = compute_muffle_cutoff_from_loss(loss_hi);

    cut_lo.is_finite()
        && cut_hi.is_finite()
        && (MIN_MUFFLE_CUTOFF_HZ..=MAX_MUFFLE_CUTOFF_HZ).contains(&cut_lo)
        && (MIN_MUFFLE_CUTOFF_HZ..=MAX_MUFFLE_CUTOFF_HZ).contains(&cut_hi)
        && cut_hi <= cut_lo + 1.0e-2
}

#[cfg(kani)]
mod harnesses {
    use super::*;

    #[kani::proof]
    fn verify_energy_conservation_3band() {
        let a = [
            f32::from(kani::any::<u8>()) * (1.5 / 255.0),
            f32::from(kani::any::<u8>()) * (1.5 / 255.0),
            f32::from(kani::any::<u8>()) * (1.5 / 255.0),
        ];
        let t = [
            f32::from(kani::any::<u8>()) * (1.5 / 255.0),
            f32::from(kani::any::<u8>()) * (1.5 / 255.0),
            f32::from(kani::any::<u8>()) * (1.5 / 255.0),
        ];
        let (_ab, _rf, _tr, ok) = check_energy_conservation_3band(a, t);
        assert!(ok);
    }

    #[kani::proof]
    fn verify_eyring_rt60_positive_finite_bounded() {
        let vol = f32::from(kani::any::<u8>()) * (5000.0 / 255.0);
        let area = f32::from(kani::any::<u8>()) * (2500.0 / 255.0);
        let abs = f32::from(kani::any::<u8>()) / 255.0;
        let (_rt60, ok) = check_rt60_bounds(vol, area, abs);
        assert!(ok);
    }

    #[kani::proof]
    fn verify_outdoor_factor_unit_interval() {
        let misses = usize::from(kani::any::<u8>());
        let total = usize::from(kani::any::<u8>());
        let (_factor, ok) = check_outdoor_factor_bounds(misses, total);
        assert!(ok);
    }

    #[kani::proof]
    fn verify_propagation_delay_and_rolloff_monotonic() {
        let raw_a = f32::from(kani::any::<u8>()) * (300.0 / 255.0);
        let raw_b = f32::from(kani::any::<u8>()) * (300.0 / 255.0);
        let d_lo = raw_a.min(raw_b);
        let d_hi = raw_a.max(raw_b);
        let ref_d = 0.25 + f32::from(kani::any::<u8>()) * (4.0 / 255.0);
        assert!(check_propagation_monotonicity(d_lo, d_hi, ref_d));
    }

    #[kani::proof]
    fn verify_muffle_cutoff_monotonic_with_loss() {
        let raw_a = f32::from(kani::any::<u8>()) / 255.0;
        let raw_b = f32::from(kani::any::<u8>()) / 255.0;
        let loss_lo = raw_a.min(raw_b);
        let loss_hi = raw_a.max(raw_b);
        assert!(check_muffle_cutoff_monotonicity(loss_lo, loss_hi));
    }
}
