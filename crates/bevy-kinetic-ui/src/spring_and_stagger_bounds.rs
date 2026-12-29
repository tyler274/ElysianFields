#![forbid(unsafe_code)]
//! Spring damping ratio basis-point clamping (`0..=20_000`), item stagger delay
//! clamping (`0..=MAX_STAGGER_MS`), and overflow-safe total sequence duration bounds
//! (`index * delay_ms <= MAX_SEQUENCE_MS`).
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

/// Minimum allowed damping ratio in basis points (`0` = undamped).
pub const MIN_DAMPING_RATIO_BPS: u16 = 0;

/// Critically damped threshold in basis points (`10_000` = zeta 1.0).
pub const CRITICALLY_DAMPED_BPS: u16 = 10_000;

/// Maximum allowed damping ratio in basis points (`20_000` = zeta 2.0 overdamped).
pub const MAX_DAMPING_RATIO_BPS: u16 = 20_000;

/// Minimum allowed per-item stagger delay in milliseconds.
pub const MIN_STAGGER_MS: u32 = 0;

/// Default per-item stagger delay in milliseconds.
pub const DEFAULT_STAGGER_MS: u32 = 45;

/// Hard upper bound for per-item stagger delay in milliseconds.
pub const MAX_STAGGER_MS: u32 = 500;

/// Hard upper bound for total stagger sequence duration in milliseconds.
pub const MAX_SEQUENCE_MS: u32 = 10_000;

/// Physical damping regime classified from a basis-point damping ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SpringDampingRegime {
    Undamped = 0,
    Underdamped = 1,
    CriticallyDamped = 2,
    Overdamped = 3,
}

/// Deterministic error returned when spring damping or stagger bounds fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticBoundError {
    /// Damping ratio exceeded [`MAX_DAMPING_RATIO_BPS`].
    DampingRatioOutOfRange { damping_bps: u16 },
    /// Stagger delay exceeded [`MAX_STAGGER_MS`].
    StaggerDelayOutOfRange { delay_ms: u32 },
    /// `index * delay_ms` overflowed `u32` or exceeded [`MAX_SEQUENCE_MS`].
    SequenceDurationExceeded { index: u32, delay_ms: u32 },
}

/// Clamps a spring damping ratio strictly into `0..=MAX_DAMPING_RATIO_BPS`.
#[must_use]
pub const fn clamp_damping_ratio_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > MAX_DAMPING_RATIO_BPS {
        MAX_DAMPING_RATIO_BPS
    } else {
        raw_bps
    }
}

/// Validates that `raw_bps` lies inside `0..=MAX_DAMPING_RATIO_BPS`.
pub const fn validate_damping_ratio_bps_pure(raw_bps: u16) -> Result<u16, KineticBoundError> {
    if raw_bps > MAX_DAMPING_RATIO_BPS {
        return Err(KineticBoundError::DampingRatioOutOfRange {
            damping_bps: raw_bps,
        });
    }
    Ok(raw_bps)
}

/// Classifies a clamped damping ratio into its physical [`SpringDampingRegime`].
#[must_use]
pub const fn classify_damping_regime_pure(raw_bps: u16) -> SpringDampingRegime {
    let eff = clamp_damping_ratio_bps_pure(raw_bps);
    if eff == 0 {
        SpringDampingRegime::Undamped
    } else if eff < CRITICALLY_DAMPED_BPS {
        SpringDampingRegime::Underdamped
    } else if eff == CRITICALLY_DAMPED_BPS {
        SpringDampingRegime::CriticallyDamped
    } else {
        SpringDampingRegime::Overdamped
    }
}

/// Clamps an item stagger delay strictly into `0..=MAX_STAGGER_MS`.
#[must_use]
pub const fn clamp_stagger_delay_ms_pure(raw_ms: u32) -> u32 {
    if raw_ms > MAX_STAGGER_MS {
        MAX_STAGGER_MS
    } else {
        raw_ms
    }
}

/// Validates that `raw_ms` lies inside `0..=MAX_STAGGER_MS`.
pub const fn validate_stagger_delay_ms_pure(raw_ms: u32) -> Result<u32, KineticBoundError> {
    if raw_ms > MAX_STAGGER_MS {
        return Err(KineticBoundError::StaggerDelayOutOfRange { delay_ms: raw_ms });
    }
    Ok(raw_ms)
}

/// Computes `index * clamp(delay_ms)` checked against `u32` overflow and [`MAX_SEQUENCE_MS`].
pub const fn checked_stagger_offset_ms_pure(
    index: u32,
    delay_ms: u32,
) -> Result<u32, KineticBoundError> {
    let eff_delay = clamp_stagger_delay_ms_pure(delay_ms);
    match index.checked_mul(eff_delay) {
        Some(total) if total <= MAX_SEQUENCE_MS => Ok(total),
        _ => Err(KineticBoundError::SequenceDurationExceeded {
            index,
            delay_ms: eff_delay,
        }),
    }
}

/// Computes a monotonic stagger offset clamped strictly into `0..=MAX_SEQUENCE_MS`.
#[must_use]
pub const fn clamped_stagger_offset_ms_pure(index: u32, delay_ms: u32) -> u32 {
    let eff_delay = clamp_stagger_delay_ms_pure(delay_ms);
    let prod = index.saturating_mul(eff_delay);
    if prod > MAX_SEQUENCE_MS {
        MAX_SEQUENCE_MS
    } else {
        prod
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_damping_ratio_and_stagger_delay_bounds() {
        let raw_bps: u16 = kani::any();
        let clamped_bps = clamp_damping_ratio_bps_pure(raw_bps);
        assert!(clamped_bps <= MAX_DAMPING_RATIO_BPS);
        match validate_damping_ratio_bps_pure(raw_bps) {
            Ok(v) => assert!(v == raw_bps && v <= MAX_DAMPING_RATIO_BPS),
            Err(KineticBoundError::DampingRatioOutOfRange { damping_bps }) => {
                assert!(damping_bps == raw_bps && raw_bps > MAX_DAMPING_RATIO_BPS);
            }
            Err(_) => assert!(false),
        }

        let raw_ms: u32 = kani::any();
        let clamped_ms = clamp_stagger_delay_ms_pure(raw_ms);
        assert!(clamped_ms <= MAX_STAGGER_MS);
        match validate_stagger_delay_ms_pure(raw_ms) {
            Ok(ms) => assert!(ms == raw_ms && ms <= MAX_STAGGER_MS),
            Err(KineticBoundError::StaggerDelayOutOfRange { delay_ms }) => {
                assert!(delay_ms == raw_ms && raw_ms > MAX_STAGGER_MS);
            }
            Err(_) => assert!(false),
        }
    }

    #[kani::proof]
    fn kani_stagger_sequence_duration_overflow_safe() {
        let index: u32 = kani::any();
        let delay_ms: u32 = kani::any();
        let eff_delay = clamp_stagger_delay_ms_pure(delay_ms);

        let clamped = clamped_stagger_offset_ms_pure(index, delay_ms);
        assert!(clamped <= MAX_SEQUENCE_MS);

        if index < u32::MAX {
            let next_clamped = clamped_stagger_offset_ms_pure(index + 1, delay_ms);
            assert!(next_clamped >= clamped);
        }

        match checked_stagger_offset_ms_pure(index, delay_ms) {
            Ok(total) => {
                let exact = u64::from(index) * u64::from(eff_delay);
                assert!(exact == u64::from(total));
                assert!(total <= MAX_SEQUENCE_MS);
            }
            Err(KineticBoundError::SequenceDurationExceeded {
                index: i,
                delay_ms: d,
            }) => {
                assert!(i == index && d == eff_delay);
                let exact = u64::from(index) * u64::from(eff_delay);
                assert!(exact > u64::from(MAX_SEQUENCE_MS));
            }
            Err(_) => assert!(false),
        }
    }
}
