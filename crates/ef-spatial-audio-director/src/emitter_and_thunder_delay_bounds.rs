//! Pure-integer active emitter cap clamping, attenuation gain basis-point clamping,
//! and overflow-safe integer thunder-delay bounds for `ef-spatial-audio-director`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.

use thiserror::Error;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const SPATIAL_AUDIO_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed active emitter cap.
pub const MIN_ACTIVE_EMITTERS: u32 = 1;
/// Default maximum concurrent spatial audio emitters.
pub const DEFAULT_MAX_ACTIVE_EMITTERS: u32 = 64;
/// Hard upper bound on concurrent spatial audio emitters.
pub const MAX_ACTIVE_EMITTERS: u32 = 256;

/// Minimum attenuation gain in basis points (`0.00%`).
pub const MIN_ATTENUATION_GAIN_BPS: u32 = 0;
/// Maximum attenuation gain in basis points (`100.00%`).
pub const MAX_ATTENUATION_GAIN_BPS: u32 = 10_000;

/// Integer speed of sound in dry air at ~20 C (m/s), matching `pan::SPEED_OF_SOUND_MPS`.
pub const SPEED_OF_SOUND_INT_MPS: u32 = 343;
/// Maximum modeled lightning strike distance in meters (50 km).
pub const MAX_LIGHTNING_DISTANCE_M: u64 = 50_000;
/// Maximum thunder crack delay in milliseconds at `MAX_LIGHTNING_DISTANCE_M`.
pub const MAX_THUNDER_DELAY_MS: u64 =
    (MAX_LIGHTNING_DISTANCE_M * 1_000) / (SPEED_OF_SOUND_INT_MPS as u64);

/// Fail-closed validation errors for emitter pools, attenuation gains, and thunder delays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SpatialAudioBoundsError {
    #[error("active spatial emitters {active} exceed cap {max_emitters}")]
    EmitterCapExceeded { active: u32, max_emitters: u32 },
    #[error("cannot release spatial emitter when active count is zero")]
    NoActiveEmitterToRelease,
    #[error("attenuation gain {gain_bps} bps exceeds max {MAX_ATTENUATION_GAIN_BPS} bps")]
    GainOutOfRangeBps { gain_bps: u32 },
    #[error("lightning distance {distance_m} m exceeds max {max_distance_m} m")]
    LightningDistanceOutOfRange {
        distance_m: u64,
        max_distance_m: u64,
    },
}

/// Bounded active spatial emitter pool state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveEmitterPoolState {
    pub active: u32,
    pub max_emitters: u32,
}

impl Default for ActiveEmitterPoolState {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ACTIVE_EMITTERS)
    }
}

impl ActiveEmitterPoolState {
    /// Constructs an empty pool state with clamped emitter cap.
    #[must_use]
    pub const fn new(requested_max_emitters: u32) -> Self {
        Self {
            active: 0,
            max_emitters: clamp_max_active_emitters(requested_max_emitters),
        }
    }

    /// Acquires one emitter slot, failing closed at `max_emitters`.
    pub const fn acquire_one(self) -> Result<Self, SpatialAudioBoundsError> {
        let cap = clamp_max_active_emitters(self.max_emitters);
        if self.active >= cap {
            return Err(SpatialAudioBoundsError::EmitterCapExceeded {
                active: self.active.saturating_add(1),
                max_emitters: cap,
            });
        }
        Ok(Self {
            active: self.active + 1,
            max_emitters: cap,
        })
    }

    /// Releases one active emitter slot, failing closed at zero.
    pub const fn release_one(self) -> Result<Self, SpatialAudioBoundsError> {
        if self.active == 0 {
            return Err(SpatialAudioBoundsError::NoActiveEmitterToRelease);
        }
        Ok(Self {
            active: self.active - 1,
            max_emitters: clamp_max_active_emitters(self.max_emitters),
        })
    }
}

/// Pure `const fn` clamp for `u32`.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `u64`.
#[must_use]
pub const fn clamp_u64(value: u64, lo: u64, hi: u64) -> u64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps an emitter cap into `[MIN_ACTIVE_EMITTERS, MAX_ACTIVE_EMITTERS]`.
#[must_use]
pub const fn clamp_max_active_emitters(requested: u32) -> u32 {
    clamp_u32(requested, MIN_ACTIVE_EMITTERS, MAX_ACTIVE_EMITTERS)
}

/// Clamps an active emitter count into `[0, clamp_max_active_emitters(requested_max)]`.
#[must_use]
pub const fn clamp_active_emitters(active: u32, requested_max: u32) -> u32 {
    clamp_u32(active, 0, clamp_max_active_emitters(requested_max))
}

/// Clamps an attenuation gain into `[MIN_ATTENUATION_GAIN_BPS, MAX_ATTENUATION_GAIN_BPS]`.
#[must_use]
pub const fn clamp_attenuation_gain_bps(raw_bps: u32) -> u32 {
    clamp_u32(raw_bps, MIN_ATTENUATION_GAIN_BPS, MAX_ATTENUATION_GAIN_BPS)
}

/// Validates an attenuation gain fail-closed against `0..=MAX_ATTENUATION_GAIN_BPS`.
pub const fn validate_attenuation_gain_bps(gain_bps: u32) -> Result<u32, SpatialAudioBoundsError> {
    if gain_bps > MAX_ATTENUATION_GAIN_BPS {
        return Err(SpatialAudioBoundsError::GainOutOfRangeBps { gain_bps });
    }
    Ok(gain_bps)
}

/// Scales a clamped base gain by a clamped attenuation factor in basis points using `u64` math.
#[must_use]
pub const fn scale_gain_by_attenuation_bps(base_gain_bps: u32, attenuation_bps: u32) -> u32 {
    let base = clamp_attenuation_gain_bps(base_gain_bps) as u64;
    let att = clamp_attenuation_gain_bps(attenuation_bps) as u64;
    ((base * att) / (MAX_ATTENUATION_GAIN_BPS as u64)) as u32
}

/// Clamps a lightning distance in meters into `[0, MAX_LIGHTNING_DISTANCE_M]`.
#[must_use]
pub const fn clamp_lightning_distance_m(distance_m: u64) -> u64 {
    clamp_u64(distance_m, 0, MAX_LIGHTNING_DISTANCE_M)
}

/// Computes exact integer thunder crack delay `distance_m * 1000 / 343` ms with `u128` safety
/// after clamping `distance_m` to `MAX_LIGHTNING_DISTANCE_M`.
#[must_use]
pub const fn thunder_delay_ms_clamped(distance_m: u64) -> u64 {
    let clamped = clamp_lightning_distance_m(distance_m);
    (((clamped as u128) * 1_000) / (SPEED_OF_SOUND_INT_MPS as u128)) as u64
}

/// Computes exact integer thunder crack delay `distance_m * 1000 / 343` ms, failing closed when
/// `distance_m > MAX_LIGHTNING_DISTANCE_M`.
pub const fn thunder_delay_ms_checked(distance_m: u64) -> Result<u64, SpatialAudioBoundsError> {
    if distance_m > MAX_LIGHTNING_DISTANCE_M {
        return Err(SpatialAudioBoundsError::LightningDistanceOutOfRange {
            distance_m,
            max_distance_m: MAX_LIGHTNING_DISTANCE_M,
        });
    }
    Ok((((distance_m as u128) * 1_000) / (SPEED_OF_SOUND_INT_MPS as u128)) as u64)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_emitter_cap_and_attenuation_gain_bps_bounds() {
        let raw_max: u32 = kani::any();
        let raw_active: u32 = kani::any();
        let raw_gain: u32 = kani::any();
        let raw_att: u32 = kani::any();

        let eff_max = clamp_max_active_emitters(raw_max);
        assert!(eff_max >= MIN_ACTIVE_EMITTERS && eff_max <= MAX_ACTIVE_EMITTERS);
        assert!(clamp_max_active_emitters(eff_max) == eff_max);

        let active = clamp_active_emitters(raw_active, raw_max);
        assert!(active <= eff_max);
        let pool = ActiveEmitterPoolState {
            active,
            max_emitters: eff_max,
        };

        match pool.acquire_one() {
            Ok(next) => {
                assert!(active < eff_max);
                assert!(next.active == active + 1 && next.active <= eff_max);
            }
            Err(SpatialAudioBoundsError::EmitterCapExceeded { .. }) => {
                assert!(active == eff_max);
            }
            Err(_) => unreachable!(),
        }

        match pool.release_one() {
            Ok(next) => {
                assert!(active > 0 && next.active == active - 1);
            }
            Err(SpatialAudioBoundsError::NoActiveEmitterToRelease) => {
                assert!(active == 0);
            }
            Err(_) => unreachable!(),
        }

        let gain = clamp_attenuation_gain_bps(raw_gain);
        assert!(gain <= MAX_ATTENUATION_GAIN_BPS);
        assert!(clamp_attenuation_gain_bps(gain) == gain);
        let scaled = scale_gain_by_attenuation_bps(raw_gain, raw_att);
        assert!(scaled <= MAX_ATTENUATION_GAIN_BPS);
        assert!(scaled <= gain);
    }

    #[kani::proof]
    fn kani_thunder_delay_ms_monotonic_and_overflow_safe() {
        let d1: u64 = kani::any();
        let d2: u64 = kani::any();

        let delay1 = thunder_delay_ms_clamped(d1);
        let delay2 = thunder_delay_ms_clamped(d2);
        let c1 = clamp_lightning_distance_m(d1);
        let expected1 = (((c1 as u128) * 1_000) / (SPEED_OF_SOUND_INT_MPS as u128)) as u64;

        assert!(delay1 == expected1);
        assert!(delay1 <= MAX_THUNDER_DELAY_MS);
        assert!(delay2 <= MAX_THUNDER_DELAY_MS);
        if d1 <= d2 {
            assert!(delay1 <= delay2);
        }

        match thunder_delay_ms_checked(d1) {
            Ok(checked) => {
                assert!(d1 <= MAX_LIGHTNING_DISTANCE_M);
                assert!(checked == delay1);
            }
            Err(SpatialAudioBoundsError::LightningDistanceOutOfRange {
                distance_m,
                max_distance_m,
            }) => {
                assert!(d1 > MAX_LIGHTNING_DISTANCE_M);
                assert!(distance_m == d1 && max_distance_m == MAX_LIGHTNING_DISTANCE_M);
            }
            Err(_) => unreachable!(),
        }
    }
}
