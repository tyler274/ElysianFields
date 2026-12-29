//! Bounded pure-integer SPH/XPBD fluid particle pool caps, wetness/porosity
//! clamping (`0..=10_000` bps), monotonic evaporation decay, and exact rain runoff
//! conservation (`absorbed + runoff == rain_input`).
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const FLUID_BPS_SCALE: u16 = 10_000;

/// Hard ceiling for bounded SPH/XPBD particle pools.
pub const MAX_FLUID_PARTICLE_POOL_CAP: u32 = 262_144;

/// Default particle pool cap for real-time tabletop and character weather coupling.
pub const DEFAULT_FLUID_PARTICLE_CAP: u32 = 65_536;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const FLUID_WETNESS_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by bounded fluid particle pool operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FluidPoolBoundsError {
    #[error("fluid particle pool cap must be at least 1")]
    ZeroPoolCap,
    #[error("fluid particle pool cap {cap} exceeds maximum {max}")]
    PoolCapTooLarge { cap: u32, max: u32 },
}

/// Clamps any wetness value into `0..=10_000` bps.
#[must_use]
pub const fn clamp_wetness_bps_pure(raw: u16) -> u16 {
    if raw > FLUID_BPS_SCALE {
        FLUID_BPS_SCALE
    } else {
        raw
    }
}

/// Clamps any material porosity value into `0..=10_000` bps.
#[must_use]
pub const fn clamp_porosity_bps_pure(raw: u16) -> u16 {
    if raw > FLUID_BPS_SCALE {
        FLUID_BPS_SCALE
    } else {
        raw
    }
}

/// Spawns up to `requested` particles while strictly enforcing `next_active <= cap`.
///
/// Returns `(next_active, granted, rejected)` where:
/// - `next_active <= cap` (when `active <= cap`)
/// - `granted + rejected == requested`
/// - `active + granted == next_active`
#[must_use]
pub const fn spawn_particles_bounded_pure(
    active: u32,
    requested: u32,
    cap: u32,
) -> (u32, u32, u32) {
    let headroom = cap.saturating_sub(active);
    let granted = if requested <= headroom {
        requested
    } else {
        headroom
    };
    let rejected = requested - granted;
    let next_active = active.saturating_add(granted);
    (next_active, granted, rejected)
}

/// Retires up to `retire` active particles without underflow.
///
/// Returns `(next_active, actual_retired)` where `next_active + actual_retired == active`.
#[must_use]
pub const fn retire_particles_bounded_pure(active: u32, retire: u32) -> (u32, u32) {
    let actual_retired = if retire <= active { retire } else { active };
    (active - actual_retired, actual_retired)
}

/// Computes rain absorption vs runoff in `0..=10_000` bps with exact conservation.
///
/// Returns `(absorbed_bps, runoff_bps)` guaranteeing:
/// - `absorbed_bps + runoff_bps == clamp_wetness_bps_pure(rain_input_bps)`
/// - `clamp_wetness_bps_pure(wetness_bps) + absorbed_bps <= 10_000`
#[must_use]
pub const fn split_rain_absorption_and_runoff_pure(
    wetness_bps: u16,
    porosity_bps: u16,
    rain_input_bps: u16,
) -> (u16, u16) {
    let wet = clamp_wetness_bps_pure(wetness_bps);
    let por = clamp_porosity_bps_pure(porosity_bps);
    let rain = clamp_wetness_bps_pure(rain_input_bps);

    let dry_capacity = FLUID_BPS_SCALE - wet;
    let max_absorbable = ((rain as u32) * (por as u32) / (FLUID_BPS_SCALE as u32)) as u16;
    let absorbed = if max_absorbable <= dry_capacity {
        max_absorbable
    } else {
        dry_capacity
    };
    let runoff = rain - absorbed;
    (absorbed, runoff)
}

/// Applies monotonic evaporation decay, clamping output strictly within `0..=10_000` bps
/// and guaranteeing `next <= clamp_wetness_bps_pure(wetness_bps)`.
#[must_use]
pub const fn step_evaporation_decay_pure(wetness_bps: u16, evap_delta_bps: u16) -> u16 {
    let wet = clamp_wetness_bps_pure(wetness_bps);
    wet.saturating_sub(evap_delta_bps)
}

/// Result of one pure-integer rain absorption, runoff, and evaporation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WetnessStepOutcome {
    pub next_wetness_bps: u16,
    pub retained_bps: u16,
    pub runoff_bps: u16,
    pub evaporated_bps: u16,
    pub clamped_rain_input_bps: u16,
    pub conservation_verified: bool,
}

/// Advances one surface wetness cell using bounded rain absorption, exact runoff
/// conservation, and monotonic evaporation decay.
#[must_use]
pub const fn step_wetness_rain_and_evap_pure(
    wetness_bps: u16,
    porosity_bps: u16,
    rain_input_bps: u16,
    evap_delta_bps: u16,
) -> WetnessStepOutcome {
    let wet = clamp_wetness_bps_pure(wetness_bps);
    let clamped_rain = clamp_wetness_bps_pure(rain_input_bps);
    let (retained, runoff) = split_rain_absorption_and_runoff_pure(wet, porosity_bps, clamped_rain);
    let wet_after_rain = wet + retained;
    let next_wetness = step_evaporation_decay_pure(wet_after_rain, evap_delta_bps);
    let evaporated = wet_after_rain - next_wetness;
    let conservation_verified = (retained + runoff) == clamped_rain
        && wet_after_rain <= FLUID_BPS_SCALE
        && next_wetness <= wet_after_rain;

    WetnessStepOutcome {
        next_wetness_bps: next_wetness,
        retained_bps: retained,
        runoff_bps: runoff,
        evaporated_bps: evaporated,
        clamped_rain_input_bps: clamped_rain,
        conservation_verified,
    }
}

/// Bounded SPH/XPBD particle pool accounting state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FluidParticlePoolState {
    pub active_count: u32,
    pub max_cap: u32,
    pub total_spawned: u64,
    pub total_retired: u64,
    pub total_rejected: u64,
}

impl FluidParticlePoolState {
    /// Creates a new bounded fluid particle pool validating `1..=MAX_FLUID_PARTICLE_POOL_CAP`.
    pub const fn new(max_cap: u32) -> Result<Self, FluidPoolBoundsError> {
        if max_cap == 0 {
            return Err(FluidPoolBoundsError::ZeroPoolCap);
        }
        if max_cap > MAX_FLUID_PARTICLE_POOL_CAP {
            return Err(FluidPoolBoundsError::PoolCapTooLarge {
                cap: max_cap,
                max: MAX_FLUID_PARTICLE_POOL_CAP,
            });
        }
        Ok(Self {
            active_count: 0,
            max_cap,
            total_spawned: 0,
            total_retired: 0,
            total_rejected: 0,
        })
    }

    /// Spawns up to `requested` particles, returning `(granted, rejected)`.
    pub fn spawn(&mut self, requested: u32) -> (u32, u32) {
        let (next_active, granted, rejected) =
            spawn_particles_bounded_pure(self.active_count, requested, self.max_cap);
        self.active_count = next_active;
        self.total_spawned = self.total_spawned.saturating_add(u64::from(granted));
        self.total_rejected = self.total_rejected.saturating_add(u64::from(rejected));
        (granted, rejected)
    }

    /// Retires up to `count` active particles, returning the actual retired count.
    pub fn retire(&mut self, count: u32) -> u32 {
        let (next_active, actual_retired) = retire_particles_bounded_pure(self.active_count, count);
        self.active_count = next_active;
        self.total_retired = self.total_retired.saturating_add(u64::from(actual_retired));
        actual_retired
    }

    /// Verifies exact conservation (`active + total_retired == total_spawned`) and cap bound.
    #[must_use]
    pub const fn invariants_hold(&self) -> bool {
        if self.active_count > self.max_cap {
            return false;
        }
        match (self.active_count as u64).checked_add(self.total_retired) {
            Some(total) => total == self.total_spawned,
            None => false,
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that bounded spawning and retirement never exceed the
    /// particle cap, never overflow/underflow, and preserve exact particle counts.
    #[kani::proof]
    fn proof_fluid_pool_spawn_retire_conserved() {
        let active: u32 = kani::any();
        let requested: u32 = kani::any();
        let cap: u32 = kani::any();

        let (next_active, granted, rejected) = spawn_particles_bounded_pure(active, requested, cap);
        assert!(granted.checked_add(rejected) == Some(requested));
        assert!(active.checked_add(granted) == Some(next_active));
        if active <= cap {
            assert!(next_active <= cap);
        }

        let retire: u32 = kani::any();
        let (after_retire, actual_retired) = retire_particles_bounded_pure(next_active, retire);
        assert!(after_retire.checked_add(actual_retired) == Some(next_active));
        assert!(after_retire <= next_active);
    }

    /// Proves unconditionally that wetness/porosity clamping, rain runoff conservation,
    /// and monotonic evaporation decay hold across all `u16` inputs.
    #[kani::proof]
    fn proof_wetness_runoff_and_evaporation_invariants() {
        let wetness: u16 = kani::any();
        let porosity: u16 = kani::any();
        let rain: u16 = kani::any();
        let evap: u16 = kani::any();

        let outcome = step_wetness_rain_and_evap_pure(wetness, porosity, rain, evap);
        assert!(outcome.conservation_verified);
        assert!(outcome.next_wetness_bps <= FLUID_BPS_SCALE);
        assert!(outcome.retained_bps + outcome.runoff_bps == outcome.clamped_rain_input_bps);

        let decayed = step_evaporation_decay_pure(wetness, evap);
        assert!(decayed <= clamp_wetness_bps_pure(wetness));
        assert!(decayed <= FLUID_BPS_SCALE);
    }
}
