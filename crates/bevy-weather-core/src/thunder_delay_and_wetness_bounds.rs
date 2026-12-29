#![forbid(unsafe_code)]
//! Pure-integer acoustic thunder crack delay bounds and Silver Palace skin /
//! upper-chest / cleavage / garment dynamic wetness ODE bounds (`0..=10_000` bps).
//!
//! Pure-Rust, zero floats, deterministic, `serde`-serializable, and `wasm32`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum temperature-adjusted speed of sound in meters per second (`-50 C`).
pub const MIN_SPEED_OF_SOUND_M_S: u64 = 300;
/// Nominal speed of sound in meters per second (`20 C` dry air).
pub const DEFAULT_SPEED_OF_SOUND_M_S: u64 = 343;
/// Maximum temperature-adjusted speed of sound in meters per second (`+60 C`).
pub const MAX_SPEED_OF_SOUND_M_S: u64 = 380;
/// Maximum modeled lightning-to-listener distance in meters (`50 km`).
pub const MAX_THUNDER_DISTANCE_M: u64 = 50_000;
/// Lower bound for integer Celsius temperature clamping.
pub const MIN_TEMP_C: i32 = -50;
/// Upper bound for integer Celsius temperature clamping.
pub const MAX_TEMP_C: i32 = 60;
/// Full saturation ceiling for wetness and rate parameters in basis points.
pub const MAX_WETNESS_BPS: u32 = 10_000;

/// Errors emitted by checked thunder-delay and wetness ODE validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WeatherBoundsError {
    /// Acoustic speed fell outside supported physical bounds.
    #[error(
        "speed_of_sound_m_s {speed_m_s} out of bounds ({MIN_SPEED_OF_SOUND_M_S}..={MAX_SPEED_OF_SOUND_M_S})"
    )]
    InvalidSpeedOfSound {
        /// Supplied speed of sound in m/s.
        speed_m_s: u64,
    },
    /// Distance exceeded the modeled hearing horizon.
    #[error("thunder distance_m {distance_m} exceeds max {MAX_THUNDER_DISTANCE_M}")]
    DistanceOutOfBounds {
        /// Supplied distance in meters.
        distance_m: u64,
    },
    /// Wetness or rate parameter exceeded `MAX_WETNESS_BPS` (`10_000`).
    #[error("wetness parameter '{field}' value {value} exceeds max {MAX_WETNESS_BPS} bps")]
    WetnessBpsOutOfBounds {
        /// Pure-ASCII parameter field name.
        field: &'static str,
        /// Supplied basis-point value.
        value: u32,
    },
}

/// Computes integer temperature-adjusted speed of sound in m/s (zero floats).
///
/// Uses `331 + (temp_c * 6) / 10` clamped into `300..=380` m/s.
#[must_use]
pub const fn speed_of_sound_from_temp_c(temp_c: i32) -> u64 {
    let clamped_temp = if temp_c < MIN_TEMP_C {
        MIN_TEMP_C
    } else if temp_c > MAX_TEMP_C {
        MAX_TEMP_C
    } else {
        temp_c
    };
    let delta = (clamped_temp * 6) / 10;
    let raw = 331i32 + delta;
    if raw < MIN_SPEED_OF_SOUND_M_S as i32 {
        MIN_SPEED_OF_SOUND_M_S
    } else if raw > MAX_SPEED_OF_SOUND_M_S as i32 {
        MAX_SPEED_OF_SOUND_M_S
    } else {
        raw as u64
    }
}

/// Computes exact integer acoustic thunder crack delay in milliseconds.
///
/// Fails closed on out-of-range distance or speed of sound (zero divide-by-zero).
pub fn compute_thunder_delay_ms(
    distance_m: u64,
    speed_of_sound_m_s: u64,
) -> Result<u64, WeatherBoundsError> {
    if !(MIN_SPEED_OF_SOUND_M_S..=MAX_SPEED_OF_SOUND_M_S).contains(&speed_of_sound_m_s) {
        return Err(WeatherBoundsError::InvalidSpeedOfSound {
            speed_m_s: speed_of_sound_m_s,
        });
    }
    if distance_m > MAX_THUNDER_DISTANCE_M {
        return Err(WeatherBoundsError::DistanceOutOfBounds { distance_m });
    }
    let numerator = u128::from(distance_m).saturating_mul(1_000);
    let delay_ms = numerator / u128::from(speed_of_sound_m_s);
    Ok(delay_ms as u64)
}

/// Clamped overflow-safe thunder delay in milliseconds (never panics or divides by zero).
#[must_use]
pub const fn compute_thunder_delay_ms_clamped(distance_m: u64, temp_c: i32) -> u64 {
    let clamped_dist = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    let speed = speed_of_sound_from_temp_c(temp_c);
    let numerator = (clamped_dist as u128).saturating_mul(1_000);
    (numerator / (speed as u128)) as u64
}

/// Pure-integer mass-conserving gravity runoff transfer between two bounded zones.
///
/// Returns `(next_source_bps, next_dest_bps, transferred_bps)`.
/// Both outputs stay strictly within `0..=MAX_WETNESS_BPS` and total mass is conserved.
#[must_use]
pub const fn conservative_runoff_bps(
    source_bps: u32,
    dest_bps: u32,
    requested_bps: u32,
) -> (u32, u32, u32) {
    let src = if source_bps > MAX_WETNESS_BPS {
        MAX_WETNESS_BPS
    } else {
        source_bps
    };
    let dst = if dest_bps > MAX_WETNESS_BPS {
        MAX_WETNESS_BPS
    } else {
        dest_bps
    };
    let room = MAX_WETNESS_BPS - dst;
    let by_req = if requested_bps < src {
        requested_bps
    } else {
        src
    };
    let transferred = if by_req < room { by_req } else { room };
    (src - transferred, dst + transferred, transferred)
}

/// Pure-integer monotonic drying step for a single wetness zone.
///
/// Returns `(next_bps, evaporated_bps)` guaranteeing `next_bps <= current_clamped`
/// and `next_bps + evaporated_bps == current_clamped`.
#[must_use]
pub const fn dry_step_monotone_bps(current_bps: u32, dry_rate_bps: u32) -> (u32, u32) {
    let current = if current_bps > MAX_WETNESS_BPS {
        MAX_WETNESS_BPS
    } else {
        current_bps
    };
    let evap = if dry_rate_bps < current {
        dry_rate_bps
    } else {
        current
    };
    (current - evap, evap)
}

/// Pure-integer wetness state across Silver Palace anatomical/garment flow zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WetnessZoneSnapshot {
    /// Upper-chest exposed skin wetness (`0..=10_000` bps).
    pub skin_upper_chest_bps: u32,
    /// Clavicle pooling wetness (`0..=10_000` bps).
    pub clavicle_pool_bps: u32,
    /// Cleavage channel runoff wetness (`0..=10_000` bps).
    pub cleavage_channel_bps: u32,
    /// Garment/fabric absorption wetness (`0..=10_000` bps).
    pub garment_fabric_bps: u32,
    /// Cumulative mass evaporated across all steps (for conservation auditing).
    pub cumulative_evaporated_bps: u64,
    /// Cumulative runoff overflowing past zone capacity.
    pub cumulative_runoff_lost_bps: u64,
}

impl WetnessZoneSnapshot {
    /// Total currently retained wetness across all four zones in basis points.
    #[must_use]
    pub const fn total_retained_bps(&self) -> u64 {
        (self.skin_upper_chest_bps as u64)
            + (self.clavicle_pool_bps as u64)
            + (self.cleavage_channel_bps as u64)
            + (self.garment_fabric_bps as u64)
    }

    /// Total accounted wetness mass (`retained + evaporated + runoff_lost`).
    #[must_use]
    pub const fn total_accounted_bps(&self) -> u64 {
        self.total_retained_bps()
            .saturating_add(self.cumulative_evaporated_bps)
            .saturating_add(self.cumulative_runoff_lost_bps)
    }
}

/// Per-step pure-integer rain intake, shelter, runoff, and drying parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WetnessStepConfig {
    /// Raw ambient rain intake per step (`0..=10_000` bps).
    pub rain_intake_bps: u32,
    /// Overhead shelter occlusion (`0` = open sky, `10_000` = fully dry).
    pub overhead_shelter_bps: u32,
    /// Gravity runoff transfer ceiling per edge (`0..=10_000` bps).
    pub runoff_transfer_bps: u32,
    /// Exposed skin evaporation rate per step (`0..=10_000` bps).
    pub skin_dry_rate_bps: u32,
    /// Fabric/garment evaporation rate per step (`0..=10_000` bps).
    pub garment_dry_rate_bps: u32,
}

impl WetnessStepConfig {
    /// Validates all fields lie strictly within `0..=MAX_WETNESS_BPS`.
    pub fn validate(&self) -> Result<(), WeatherBoundsError> {
        let checks = [
            ("rain_intake_bps", self.rain_intake_bps),
            ("overhead_shelter_bps", self.overhead_shelter_bps),
            ("runoff_transfer_bps", self.runoff_transfer_bps),
            ("skin_dry_rate_bps", self.skin_dry_rate_bps),
            ("garment_dry_rate_bps", self.garment_dry_rate_bps),
        ];
        for (field, value) in checks {
            if value > MAX_WETNESS_BPS {
                return Err(WeatherBoundsError::WetnessBpsOutOfBounds { field, value });
            }
        }
        Ok(())
    }

    /// Computes shelter-attenuated rain intake in basis points.
    #[must_use]
    pub const fn effective_intake_bps(&self) -> u32 {
        let open_bps = MAX_WETNESS_BPS.saturating_sub(self.overhead_shelter_bps);
        ((self.rain_intake_bps as u64 * open_bps as u64) / MAX_WETNESS_BPS as u64) as u32
    }
}

/// Advances the pure-integer wetness ODE by one bounded, mass-conserving step.
pub fn step_wetness_ode_bounded(
    state: WetnessZoneSnapshot,
    cfg: &WetnessStepConfig,
) -> Result<(WetnessZoneSnapshot, u32), WeatherBoundsError> {
    cfg.validate()?;

    let intake = cfg.effective_intake_bps();
    let chest_sum = state.skin_upper_chest_bps.saturating_add(intake);
    let (mut chest, intake_overflow) = if chest_sum > MAX_WETNESS_BPS {
        (MAX_WETNESS_BPS, (chest_sum - MAX_WETNESS_BPS) as u64)
    } else {
        (chest_sum, 0)
    };

    let mut clavicle = state.clavicle_pool_bps.min(MAX_WETNESS_BPS);
    let mut cleavage = state.cleavage_channel_bps.min(MAX_WETNESS_BPS);
    let mut garment = state.garment_fabric_bps.min(MAX_WETNESS_BPS);

    let (next_chest, next_clavicle, _) =
        conservative_runoff_bps(chest, clavicle, cfg.runoff_transfer_bps);
    chest = next_chest;
    clavicle = next_clavicle;

    let (next_clavicle, next_cleavage, _) =
        conservative_runoff_bps(clavicle, cleavage, cfg.runoff_transfer_bps);
    clavicle = next_clavicle;
    cleavage = next_cleavage;

    let (next_cleavage, next_garment, _) =
        conservative_runoff_bps(cleavage, garment, cfg.runoff_transfer_bps);
    cleavage = next_cleavage;
    garment = next_garment;

    let (chest_d, evap_chest) = dry_step_monotone_bps(chest, cfg.skin_dry_rate_bps);
    let (clavicle_d, evap_clavicle) = dry_step_monotone_bps(clavicle, cfg.skin_dry_rate_bps);
    let (cleavage_d, evap_cleavage) = dry_step_monotone_bps(cleavage, cfg.skin_dry_rate_bps);
    let (garment_d, evap_garment) = dry_step_monotone_bps(garment, cfg.garment_dry_rate_bps);

    let step_evap = (evap_chest as u64)
        + (evap_clavicle as u64)
        + (evap_cleavage as u64)
        + (evap_garment as u64);

    let next = WetnessZoneSnapshot {
        skin_upper_chest_bps: chest_d,
        clavicle_pool_bps: clavicle_d,
        cleavage_channel_bps: cleavage_d,
        garment_fabric_bps: garment_d,
        cumulative_evaporated_bps: state.cumulative_evaporated_bps.saturating_add(step_evap),
        cumulative_runoff_lost_bps: state
            .cumulative_runoff_lost_bps
            .saturating_add(intake_overflow),
    };
    Ok((next, intake))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves temperature-adjusted speed of sound stays strictly positive and bounded,
    /// and clamped thunder delay never panics or exceeds the physical upper bound.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_thunder_delay_bounded_no_div_zero() {
        let distance_m: u64 = kani::any();
        let temp_c: i32 = kani::any();

        let speed = speed_of_sound_from_temp_c(temp_c);
        assert!(speed >= MIN_SPEED_OF_SOUND_M_S);
        assert!(speed <= MAX_SPEED_OF_SOUND_M_S);

        let delay_ms = compute_thunder_delay_ms_clamped(distance_m, temp_c);
        let max_delay = (MAX_THUNDER_DISTANCE_M * 1_000) / MIN_SPEED_OF_SOUND_M_S;
        assert!(delay_ms <= max_delay);
    }

    /// Proves gravity runoff strictly conserves mass and keeps both zones `<= 10_000` bps,
    /// and drying is strictly non-increasing and conserves `next + evap == current`.
    /// Unconditional proof (zero escapes).
    #[kani::proof]
    fn prove_wetness_runoff_conserves_and_drying_monotone() {
        let source_bps: u32 = kani::any();
        let dest_bps: u32 = kani::any();
        let requested_bps: u32 = kani::any();
        let dry_rate_bps: u32 = kani::any();

        let src_c = if source_bps > MAX_WETNESS_BPS {
            MAX_WETNESS_BPS
        } else {
            source_bps
        };
        let dst_c = if dest_bps > MAX_WETNESS_BPS {
            MAX_WETNESS_BPS
        } else {
            dest_bps
        };

        let (next_src, next_dst, transferred) =
            conservative_runoff_bps(source_bps, dest_bps, requested_bps);
        assert!(next_src <= MAX_WETNESS_BPS);
        assert!(next_dst <= MAX_WETNESS_BPS);
        assert!(next_src + next_dst == src_c + dst_c);
        assert!(transferred <= src_c && transferred <= requested_bps);

        let (dried, evap) = dry_step_monotone_bps(source_bps, dry_rate_bps);
        assert!(dried <= src_c);
        assert!(dried + evap == src_c);
    }
}
