#![forbid(unsafe_code)]
//! Deterministic ray-bounce depth clamping (`0..=MAX_BOUNCE_DEPTH`),
//! surface absorption basis-point clamping (`0..=10_000`), and monotonic
//! reflection energy attenuation (`reflected <= incident`).
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

/// Minimum allowed ray-bounce depth (direct path only).
pub const MIN_BOUNCE_DEPTH: u8 = 0;

/// Default maximum ray-bounce depth for tabletop acoustics.
pub const DEFAULT_MAX_BOUNCE_DEPTH: u8 = 4;

/// Hard upper bound for ray-bounce depth.
pub const MAX_BOUNCE_DEPTH: u8 = 16;

/// Basis-point denominator for acoustic surface absorption (`10_000` = 100% absorbed).
pub const ABSORPTION_BPS_SCALE: u16 = 10_000;

/// Re-exported early reflection tap ceiling from `bevy_binaural_dsp`.
pub const DEFAULT_MAX_REFLECTION_TAPS: usize = bevy_binaural_dsp::MAX_EARLY_TAPS;

/// Deterministic error returned when ray-bounce or absorption bounds are violated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcousticBoundError {
    /// Ray-bounce depth exceeded [`MAX_BOUNCE_DEPTH`].
    BounceDepthExceeded { depth: u8, max_depth: u8 },
    /// Absorption coefficient exceeded [`ABSORPTION_BPS_SCALE`].
    AbsorptionOutOfRange { absorption_bps: u16 },
}

/// Clamps a ray-bounce depth strictly into `0..=MAX_BOUNCE_DEPTH`.
#[must_use]
pub const fn clamp_bounce_depth_pure(depth: u8) -> u8 {
    if depth > MAX_BOUNCE_DEPTH {
        MAX_BOUNCE_DEPTH
    } else {
        depth
    }
}

/// Validates that `depth` lies within `0..=MAX_BOUNCE_DEPTH`.
pub const fn validate_bounce_depth_pure(depth: u8) -> Result<u8, AcousticBoundError> {
    if depth > MAX_BOUNCE_DEPTH {
        return Err(AcousticBoundError::BounceDepthExceeded {
            depth,
            max_depth: MAX_BOUNCE_DEPTH,
        });
    }
    Ok(depth)
}

/// Clamps an acoustic absorption coefficient into `0..=ABSORPTION_BPS_SCALE`.
#[must_use]
pub const fn clamp_absorption_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > ABSORPTION_BPS_SCALE {
        ABSORPTION_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Validates that an acoustic absorption coefficient lies within `0..=ABSORPTION_BPS_SCALE`.
pub const fn validate_absorption_bps_pure(raw_bps: u16) -> Result<u16, AcousticBoundError> {
    if raw_bps > ABSORPTION_BPS_SCALE {
        return Err(AcousticBoundError::AbsorptionOutOfRange {
            absorption_bps: raw_bps,
        });
    }
    Ok(raw_bps)
}

/// Computes integer reflected energy after one bounce:
/// `reflected = floor(incident_energy * (10_000 - clamp(absorption_bps)) / 10_000)`.
///
/// Guarantees `reflected <= incident_energy` with zero overflow.
#[must_use]
pub const fn reflect_energy_bps_pure(incident_energy: u32, absorption_bps: u16) -> u32 {
    let eff_abs = clamp_absorption_bps_pure(absorption_bps) as u64;
    let reflect_bps = (ABSORPTION_BPS_SCALE as u64) - eff_abs;
    let reflected = ((incident_energy as u64) * reflect_bps) / (ABSORPTION_BPS_SCALE as u64);
    reflected as u32
}

/// Applies `clamp_bounce_depth_pure(bounces)` successive reflections monotonically,
/// guaranteeing `final_energy <= incident_energy`.
#[must_use]
pub const fn attenuate_multi_bounce_energy_pure(
    incident_energy: u32,
    absorption_bps: u16,
    bounces: u8,
) -> u32 {
    let eff_bounces = clamp_bounce_depth_pure(bounces);
    let mut energy = incident_energy;
    let mut step = 0;
    while step < eff_bounces {
        energy = reflect_energy_bps_pure(energy, absorption_bps);
        step += 1;
    }
    energy
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_bounce_depth_and_absorption_bps_bounds() {
        let depth: u8 = kani::any();
        let clamped_depth = clamp_bounce_depth_pure(depth);
        assert!(clamped_depth <= MAX_BOUNCE_DEPTH);

        match validate_bounce_depth_pure(depth) {
            Ok(d) => assert!(d == depth && d <= MAX_BOUNCE_DEPTH),
            Err(AcousticBoundError::BounceDepthExceeded {
                depth: bad,
                max_depth,
            }) => {
                assert!(bad == depth && max_depth == MAX_BOUNCE_DEPTH && depth > MAX_BOUNCE_DEPTH);
            }
            Err(_) => assert!(false),
        }

        let raw_abs: u16 = kani::any();
        let clamped_abs = clamp_absorption_bps_pure(raw_abs);
        assert!(clamped_abs <= ABSORPTION_BPS_SCALE);

        match validate_absorption_bps_pure(raw_abs) {
            Ok(a) => assert!(a == raw_abs && a <= ABSORPTION_BPS_SCALE),
            Err(AcousticBoundError::AbsorptionOutOfRange { absorption_bps }) => {
                assert!(absorption_bps == raw_abs && raw_abs > ABSORPTION_BPS_SCALE);
            }
            Err(_) => assert!(false),
        }
    }

    #[kani::proof]
    fn kani_reflection_energy_monotonic_attenuation() {
        let incident: u32 = kani::any();
        let abs_bps: u16 = kani::any();
        let eff_abs = clamp_absorption_bps_pure(abs_bps);

        let one = reflect_energy_bps_pure(incident, abs_bps);
        assert!(one <= incident);
        if eff_abs == ABSORPTION_BPS_SCALE {
            assert!(one == 0);
        }
        if eff_abs == 0 {
            assert!(one == incident);
        }

        let two = reflect_energy_bps_pure(one, abs_bps);
        assert!(two <= one);
        assert!(two <= incident);
    }
}
