//! Pure-integer binaural HRTF ITD sample clamping, overflow-safe acoustic
//! thunder propagation delay (`343 m/s`), ILD stereo gain clamping
//! (`0..=10_000` bps), and peak-linked mix limiter bounds.
//!
//! Reuses [`MIN_SAMPLE_RATE_HZ`] and [`MAX_SAMPLE_RATE_HZ`]. Zero Bevy, zero
//! floats, zero unordered maps, zero wall-clock calls, zero RNG, and
//! `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};

use crate::{MAX_SAMPLE_RATE_HZ, MIN_SAMPLE_RATE_HZ};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const HRTF_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Standard integer speed of sound in dry air at 20 C (m/s).
pub const SPEED_OF_SOUND_INT_M_S: u64 = 343;

/// Default spherical head radius in millimeters (`88 mm`, conservative for `87.5 mm`).
pub const DEFAULT_HEAD_RADIUS_MM: u32 = 88;

/// Minimum supported spherical head radius in millimeters.
pub const MIN_HEAD_RADIUS_MM: u32 = 40;

/// Maximum supported spherical head radius in millimeters.
pub const MAX_HEAD_RADIUS_MM: u32 = 150;

/// Maximum stereo ILD gain in basis points (`10_000 = 1.00x`).
pub const MAX_GAIN_BPS: u16 = 10_000;

/// Maximum positive Q15 signed sample magnitude.
pub const Q15_MAX_MAG: i32 = 32_767;

/// Basis-point denominator for integer gain scaling.
const BPS_DENOM: u128 = 10_000;

/// Clamped stereo ILD gain pair in basis points (`0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StereoGainPairBps {
    /// Left-ear gain in basis points (`0..=10_000`).
    pub left_bps: u16,
    /// Right-ear gain in basis points (`0..=10_000`).
    pub right_bps: u16,
}

/// Computes a conservative integer upper bound on Woodworth ITD samples
/// (`ceil(radius * 2.6 * sample_rate / 343)`) for clamped sample rate and head
/// radius parameters.
#[must_use]
pub const fn max_itd_samples_pure(sample_rate_hz: u32, head_radius_mm: u32) -> u32 {
    let sr = if sample_rate_hz < MIN_SAMPLE_RATE_HZ {
        MIN_SAMPLE_RATE_HZ
    } else if sample_rate_hz > MAX_SAMPLE_RATE_HZ {
        MAX_SAMPLE_RATE_HZ
    } else {
        sample_rate_hz
    };
    let radius = if head_radius_mm < MIN_HEAD_RADIUS_MM {
        MIN_HEAD_RADIUS_MM
    } else if head_radius_mm > MAX_HEAD_RADIUS_MM {
        MAX_HEAD_RADIUS_MM
    } else {
        head_radius_mm
    };
    // 2.6 / 1000 m/mm = 26 / 10_000; divide by 343 m/s -> denom 3_430_000.
    let denom = BPS_DENOM * (SPEED_OF_SOUND_INT_M_S as u128);
    let num = (radius as u128) * 26_u128 * (sr as u128);
    num.div_ceil(denom) as u32
}

/// Clamps a signed interaural time delay (samples) strictly within `[-max_itd, +max_itd]`.
#[must_use]
pub const fn clamp_itd_samples_pure(
    raw_itd_samples: i32,
    sample_rate_hz: u32,
    head_radius_mm: u32,
) -> i32 {
    let cap = max_itd_samples_pure(sample_rate_hz, head_radius_mm) as i32;
    if raw_itd_samples < -cap {
        -cap
    } else if raw_itd_samples > cap {
        cap
    } else {
        raw_itd_samples
    }
}

/// Computes acoustic thunder propagation delay in integer milliseconds
/// (`floor(distance_m * 1_000 / 343)`) with overflow-safe `u128` arithmetic.
#[must_use]
pub const fn acoustic_thunder_delay_ms_pure(distance_m: u32) -> u64 {
    (((distance_m as u128) * 1_000_u128) / (SPEED_OF_SOUND_INT_M_S as u128)) as u64
}

/// Clamps an ILD gain value into `0..=MAX_GAIN_BPS`.
#[must_use]
pub const fn clamp_gain_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > MAX_GAIN_BPS {
        MAX_GAIN_BPS
    } else {
        raw_bps
    }
}

/// Clamps both left and right ILD stereo gains into `0..=MAX_GAIN_BPS`.
#[must_use]
pub const fn clamp_stereo_gains_bps_pure(left_raw: u16, right_raw: u16) -> StereoGainPairBps {
    StereoGainPairBps {
        left_bps: clamp_gain_bps_pure(left_raw),
        right_bps: clamp_gain_bps_pure(right_raw),
    }
}

/// Clamps a mix-limiter ceiling into `0..=Q15_MAX_MAG`.
#[must_use]
pub const fn clamp_ceiling_q15_pure(raw_ceiling: i32) -> i32 {
    if raw_ceiling < 0 {
        0
    } else if raw_ceiling > Q15_MAX_MAG {
        Q15_MAX_MAG
    } else {
        raw_ceiling
    }
}

/// Applies ILD stereo gains and peak-linked limiting to a Q15 stereo sample pair.
///
/// Both output channels are unconditionally bounded within `[-eff_ceil, +eff_ceil]`
/// while preserving relative stereo balance when limiting engages.
#[must_use]
pub const fn mix_limit_pair_q15_pure(
    left_sample: i32,
    right_sample: i32,
    gains: StereoGainPairBps,
    ceiling_q15: i32,
) -> (i32, i32) {
    let eff_ceil = clamp_ceiling_q15_pure(ceiling_q15);
    if eff_ceil == 0 {
        return (0, 0);
    }
    let g_l = clamp_gain_bps_pure(gains.left_bps) as i128;
    let g_r = clamp_gain_bps_pure(gains.right_bps) as i128;

    let scaled_l = ((left_sample as i128) * g_l) / (BPS_DENOM as i128);
    let scaled_r = ((right_sample as i128) * g_r) / (BPS_DENOM as i128);

    let abs_l = scaled_l.unsigned_abs();
    let abs_r = scaled_r.unsigned_abs();
    let peak = if abs_l > abs_r { abs_l } else { abs_r };
    let ceil_u = eff_ceil as u128;

    if peak <= ceil_u {
        return (scaled_l as i32, scaled_r as i32);
    }

    let lim_l = (scaled_l * (ceil_u as i128)) / (peak as i128);
    let lim_r = (scaled_r * (ceil_u as i128)) / (peak as i128);
    (lim_l as i32, lim_r as i32)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_itd_clamp_and_thunder_delay_monotonic() {
        let raw_itd = kani::any::<i32>();
        let sr = kani::any::<u32>();
        let radius = kani::any::<u32>();
        let cap = max_itd_samples_pure(sr, radius) as i32;
        let clamped = clamp_itd_samples_pure(raw_itd, sr, radius);
        assert!(clamped >= -cap && clamped <= cap);

        let d1 = kani::any::<u32>();
        let d2 = kani::any::<u32>();
        let (lo, hi) = if d1 <= d2 { (d1, d2) } else { (d2, d1) };
        assert!(acoustic_thunder_delay_ms_pure(lo) <= acoustic_thunder_delay_ms_pure(hi));
        assert_eq!(acoustic_thunder_delay_ms_pure(343), 1_000);
    }

    #[kani::proof]
    fn prove_ild_gain_clamp_and_mix_limiter_bounded() {
        let left_s = kani::any::<i32>();
        let right_s = kani::any::<i32>();
        let left_g = kani::any::<u16>();
        let right_g = kani::any::<u16>();
        let raw_ceil = kani::any::<i32>();

        let gains = clamp_stereo_gains_bps_pure(left_g, right_g);
        assert!(gains.left_bps <= MAX_GAIN_BPS);
        assert!(gains.right_bps <= MAX_GAIN_BPS);

        let eff_ceil = clamp_ceiling_q15_pure(raw_ceil);
        let (ol, or) = mix_limit_pair_q15_pure(left_s, right_s, gains, raw_ceil);
        assert!(ol >= -eff_ceil && ol <= eff_ceil);
        assert!(or >= -eff_ceil && or <= eff_ceil);
    }
}
