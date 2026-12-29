//! Gravity-driven character rivulet runoff and inertial droplet shedding bridge.
//!
//! Couples zero-Bevy `bevy_weather_core::CharacterWetnessState` into
//! `avian-fluid-sim` by transporting surface water film downward across
//! anatomical zones (`UpperChest -> CleavageChannel -> BodiceHem ->
//! StockingUpper -> StockingCuff`) and detaching inertial droplets during
//! rapid torso/leg acceleration.

use bevy_weather_core::CharacterWetnessState;
use serde::{Deserialize, Serialize};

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

/// Anatomical runoff zone ordered strictly from upper torso to lower stocking cuff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RunoffZone {
    /// Upper chest and collarbone region.
    UpperChest,
    /// Central vertical bust/cleavage channel.
    CleavageChannel,
    /// Lower neckline and bodice garment hem.
    BodiceHem,
    /// Upper thigh stocking band.
    StockingUpper,
    /// Lower ankle/calf stocking cuff.
    StockingCuff,
}

impl RunoffZone {
    /// Ordered runoff chain from highest to lowest anatomical zone.
    pub const ALL: [Self; 5] = [
        Self::UpperChest,
        Self::CleavageChannel,
        Self::BodiceHem,
        Self::StockingUpper,
        Self::StockingCuff,
    ];

    /// Representative local rest anchor position (meters) relative to character root.
    #[must_use]
    pub const fn anchor_pos(self) -> [f32; 3] {
        match self {
            Self::UpperChest => [0.0, 1.38, 0.14],
            Self::CleavageChannel => [0.0, 1.24, 0.17],
            Self::BodiceHem => [0.0, 0.98, 0.15],
            Self::StockingUpper => [0.09, 0.62, 0.08],
            Self::StockingCuff => [0.09, 0.18, 0.05],
        }
    }
}

/// Physical parameters governing gravity rivulet transport and inertial shedding.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CharacterRunoffConfig {
    /// Gravity acceleration magnitude (`m/s^2`, default `9.81`).
    pub gravity_mps2: f32,
    /// Downward transport coupling rate across adjacent zones (`1/s`).
    pub rivulet_flow_rate: f32,
    /// Minimum inertial acceleration magnitude (`m/s^2`) required to shed droplets.
    pub shed_accel_threshold_mps2: f32,
    /// Maximum fraction of a zone's water mass detached per shedding tick (`[0.0, 0.6]`).
    pub max_shed_fraction_per_step: f32,
    /// Surface-tension film mass retained per zone below which shedding pauses (`kg`).
    pub retention_film_mass_kg: f32,
    /// Reference liquid film mass per zone at full `1.0` wetness (`kg`).
    pub full_zone_mass_kg: f32,
}

impl Default for CharacterRunoffConfig {
    fn default() -> Self {
        Self {
            gravity_mps2: 9.81,
            rivulet_flow_rate: 1.35,
            shed_accel_threshold_mps2: 4.5,
            max_shed_fraction_per_step: 0.35,
            retention_film_mass_kg: 0.002,
            full_zone_mass_kg: 0.04,
        }
    }
}

/// Detached liquid droplet ready to feed `DfsphSolver` or GPU splash particles.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShedDroplet {
    /// Source anatomical zone from which this droplet detached.
    pub zone: RunoffZone,
    /// World/local spawn position in meters.
    pub position: [f32; 3],
    /// Initial launch velocity in `m/s`.
    pub velocity: [f32; 3],
    /// Detached liquid mass in `kg` (`> 0.0`).
    pub mass_kg: f32,
}

/// Persistent water-film mass state across all five anatomical runoff zones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterRunoffState {
    /// Current retained water-film mass per zone (`kg`).
    pub zone_mass_kg: [f32; 5],
    /// Cumulative liquid mass detached via inertial shedding (`kg`).
    pub total_shed_mass_kg: f32,
    /// Total count of detached droplets emitted.
    pub total_shed_droplets: u64,
}

impl Default for CharacterRunoffState {
    fn default() -> Self {
        Self::dry()
    }
}

impl CharacterRunoffState {
    /// Initializes a dry runoff state.
    #[must_use]
    pub const fn dry() -> Self {
        Self {
            zone_mass_kg: [0.0; 5],
            total_shed_mass_kg: 0.0,
            total_shed_droplets: 0,
        }
    }

    /// Returns total retained water-film mass across all zones (`kg`).
    #[must_use]
    pub fn retained_mass_kg(&self) -> f32 {
        self.zone_mass_kg
            .iter()
            .copied()
            .fold(0.0_f32, |acc, v| acc + clamp_finite(v, 0.0, 10.0))
    }

    /// Returns total conserved liquid mass (`retained + shed`).
    #[must_use]
    pub fn total_liquid_mass_kg(&self) -> f32 {
        self.retained_mass_kg() + clamp_finite(self.total_shed_mass_kg, 0.0, 1000.0)
    }

    /// Returns `true` when every film mass and counter is finite and non-negative.
    #[must_use]
    pub fn is_finite_and_non_negative(&self) -> bool {
        self.zone_mass_kg.iter().all(|v| v.is_finite() && *v >= 0.0)
            && self.total_shed_mass_kg.is_finite()
            && self.total_shed_mass_kg >= 0.0
    }
}

/// Synchronizes film mass targets from `CharacterWetnessState`, advances downward
/// gravity rivulet flow across all five zones, and detaches inertial droplets
/// when `body_accel_mps2` exceeds `cfg.shed_accel_threshold_mps2`.
pub fn step_character_runoff(
    state: &mut CharacterRunoffState,
    wetness: &CharacterWetnessState,
    body_accel_mps2: [f32; 3],
    dt_s: f32,
    cfg: &CharacterRunoffConfig,
) -> Vec<ShedDroplet> {
    if !dt_s.is_finite() || dt_s <= 0.0 {
        return Vec::new();
    }
    let dt = dt_s.min(0.25);
    let w = wetness.sanitized();
    let full_m = clamp_finite(cfg.full_zone_mass_kg, 0.001, 1.0);
    let flow_rate = clamp_finite(cfg.rivulet_flow_rate, 0.0, 8.0);
    let retention = clamp_finite(cfg.retention_film_mass_kg, 0.0, full_m * 0.5);
    let thresh = clamp_finite(cfg.shed_accel_threshold_mps2, 0.1, 100.0);
    let max_shed_frac = clamp_finite(cfg.max_shed_fraction_per_step, 0.0, 0.6);
    let grav = clamp_finite(cfg.gravity_mps2, 0.0, 30.0);

    // 1. Replenish zones smoothly from authoritative CharacterWetnessState.
    let target_masses = [
        (0.5 * w.upper_chest_wetness + 0.5 * w.shoulder_wetness) * full_m,
        (0.65 * w.cleavage_channel_flux + 0.35 * w.clavicle_pool) * full_m,
        w.bodice_wicking_level * full_m,
        (0.6 * w.skirt_hem_wetness + 0.4 * w.bodice_wicking_level) * full_m,
        (0.7 * w.skirt_hem_wetness + 0.3 * w.ground_puddle_wetness) * full_m,
    ];
    for (m, target) in state.zone_mass_kg.iter_mut().zip(target_masses) {
        let cur = clamp_finite(*m, 0.0, full_m * 2.0);
        *m = cur.max(target);
    }

    // 2. Gravity-driven downward rivulet transport across adjacent zones.
    let grav_scale = (grav / 9.81).clamp(0.0, 3.0);
    let transfer_frac = clamp_finite(flow_rate * grav_scale * dt, 0.0, 0.5);
    for idx in 0..(RunoffZone::ALL.len() - 1) {
        let available = (state.zone_mass_kg[idx] - retention).max(0.0);
        let moved = (available * transfer_frac).min(available);
        state.zone_mass_kg[idx] = (state.zone_mass_kg[idx] - moved).max(0.0);
        state.zone_mass_kg[idx + 1] =
            clamp_finite(state.zone_mass_kg[idx + 1] + moved, 0.0, full_m * 2.0);
    }

    // 3. Inertial droplet shedding under rapid torso/leg acceleration.
    let ax = clamp_finite(body_accel_mps2[0], -200.0, 200.0);
    let ay = clamp_finite(body_accel_mps2[1], -200.0, 200.0);
    let az = clamp_finite(body_accel_mps2[2], -200.0, 200.0);
    let accel_mag = (ax * ax + ay * ay + az * az).sqrt();
    let mut shed = Vec::new();

    if accel_mag > thresh {
        let excess_norm = clamp_finite((accel_mag - thresh) / (thresh * 2.0), 0.0, 1.0);
        let frac = excess_norm * max_shed_frac;
        let inv_mag = 1.0 / accel_mag.max(1.0e-4);
        // Droplets detach opposite the body acceleration direction plus gravity drop.
        let launch_speed = clamp_finite(accel_mag * 0.12, 0.2, 6.0);
        let vx = -ax * inv_mag * launch_speed;
        let vy = -ay * inv_mag * launch_speed - grav * dt * 0.5;
        let vz = -az * inv_mag * launch_speed;

        for (idx, zone) in RunoffZone::ALL.into_iter().enumerate() {
            let excess_mass = (state.zone_mass_kg[idx] - retention).max(0.0);
            let detach_mass = excess_mass * frac;
            if detach_mass > 1.0e-5 {
                state.zone_mass_kg[idx] = (state.zone_mass_kg[idx] - detach_mass).max(0.0);
                if state.total_shed_mass_kg.is_finite() && state.total_shed_mass_kg >= 0.0 {
                    state.total_shed_mass_kg += detach_mass;
                } else {
                    state.total_shed_mass_kg = detach_mass;
                }
                state.total_shed_droplets = state.total_shed_droplets.saturating_add(1);
                shed.push(ShedDroplet {
                    zone,
                    position: zone.anchor_pos(),
                    velocity: [vx, vy, vz],
                    mass_kg: detach_mass,
                });
            }
        }
    }

    shed
}
