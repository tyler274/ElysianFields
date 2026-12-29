//! Pure-integer particle budget and LOD distance-culling bounds for summon VFX.
//!
//! All helpers avoid floats, unordered maps, wall-clock calls, and randomness so
//! burst clamping and active-particle invariants behave identically on native and
//! `wasm32` targets.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sequence::SummonPhase;

/// Active particle ceiling for the Ultra quality tier.
pub const MAX_PARTICLE_CAP_ULTRA: u32 = 4_096;
/// Active particle ceiling for the High quality tier.
pub const MAX_PARTICLE_CAP_HIGH: u32 = 2_048;
/// Active particle ceiling for the Medium quality tier.
pub const MAX_PARTICLE_CAP_MEDIUM: u32 = 1_024;
/// Active particle ceiling for the Low quality tier.
pub const MAX_PARTICLE_CAP_LOW: u32 = 256;
/// Hard ceiling for any single burst request regardless of tier.
pub const MAX_SINGLE_BURST_PARTICLES: u32 = 512;
/// Maximum distance in millimeters tracked for telemetry clamping (100 m).
pub const MAX_LOD_DISTANCE_MM: u32 = 100_000;
/// Near LOD band outer boundary in millimeters (8 m).
pub const LOD_NEAR_MAX_MM: u32 = 8_000;
/// Mid LOD band outer boundary in millimeters (20 m).
pub const LOD_MID_MAX_MM: u32 = 20_000;
/// Far LOD band outer boundary in millimeters (45 m); beyond this bursts are culled.
pub const LOD_FAR_MAX_MM: u32 = 45_000;
/// Basis-point denominator (`10_000` bps == 100%).
pub const BPS_SCALE: u32 = 10_000;

/// Quality tier controlling global active particle ceilings and per-burst caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VfxQualityTier {
    /// Reduced visual density for constrained GPUs and web clients.
    Low,
    /// Balanced tabletop density.
    Medium,
    /// Full desktop VFX budget.
    High,
    /// Maximum spectacle budget.
    Ultra,
}

impl VfxQualityTier {
    /// Global active particle cap for this quality tier.
    #[must_use]
    pub const fn particle_cap(self) -> u32 {
        match self {
            Self::Low => MAX_PARTICLE_CAP_LOW,
            Self::Medium => MAX_PARTICLE_CAP_MEDIUM,
            Self::High => MAX_PARTICLE_CAP_HIGH,
            Self::Ultra => MAX_PARTICLE_CAP_ULTRA,
        }
    }

    /// Maximum particles allowed in a single burst for this tier.
    #[must_use]
    pub const fn burst_cap(self) -> u32 {
        match self {
            Self::Low => 64,
            Self::Medium => 192,
            Self::High => 384,
            Self::Ultra => MAX_SINGLE_BURST_PARTICLES,
        }
    }
}

/// Distance-based LOD band governing burst density scaling and culling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleLodBand {
    /// Within `LOD_NEAR_MAX_MM`: full particle density (`10_000` bps).
    Near,
    /// Within `LOD_MID_MAX_MM`: half density (`5_000` bps).
    Mid,
    /// Within `LOD_FAR_MAX_MM`: quarter density (`2_500` bps).
    Far,
    /// Beyond `LOD_FAR_MAX_MM`: burst fully culled (`0` bps).
    Culled,
}

impl ParticleLodBand {
    /// Scaling factor in basis points (`0..=BPS_SCALE`).
    #[must_use]
    pub const fn scale_bps(self) -> u32 {
        match self {
            Self::Near => BPS_SCALE,
            Self::Mid => 5_000,
            Self::Far => 2_500,
            Self::Culled => 0,
        }
    }

    /// Returns `true` when bursts in this band are completely culled.
    #[must_use]
    pub const fn is_culled(self) -> bool {
        matches!(self, Self::Culled)
    }
}

/// Errors emitted by fail-closed particle budget operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ParticleBudgetError {
    /// Requested custom particle cap was zero.
    #[error("particle budget cap must be greater than zero")]
    ZeroBudgetCap,
    /// Requested burst size was zero.
    #[error("burst particle request must be greater than zero")]
    ZeroBurstRequest,
    /// Pool has reached its ceiling and cannot accept additional particles.
    #[error("particle budget exhausted: active {active} >= cap {cap}")]
    BudgetExhausted {
        /// Current active particle count.
        active: u32,
        /// Configured tier ceiling.
        cap: u32,
    },
}

/// Result of attempting to allocate particles for a summon burst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BurstAllocationOutcome {
    /// Selected LOD band for the burst distance.
    pub lod_band: ParticleLodBand,
    /// Requested raw particle count before phase/LOD/cap clamping.
    pub requested: u32,
    /// Number of particles actually granted from the pool.
    pub granted: u32,
    /// Number of particles dropped by phase weighting, LOD scaling, or cap headroom.
    pub dropped: u32,
    /// Resulting active particle count (always `<= cap`).
    pub active_after: u32,
}

/// Classifies a camera-to-burst distance in millimeters into a [`ParticleLodBand`].
#[must_use]
pub const fn classify_lod_band_pure(distance_mm: u32) -> ParticleLodBand {
    if distance_mm <= LOD_NEAR_MAX_MM {
        ParticleLodBand::Near
    } else if distance_mm <= LOD_MID_MAX_MM {
        ParticleLodBand::Mid
    } else if distance_mm <= LOD_FAR_MAX_MM {
        ParticleLodBand::Far
    } else {
        ParticleLodBand::Culled
    }
}

/// Returns the particle density weight in basis points for a [`SummonPhase`].
#[must_use]
pub const fn summon_phase_particle_weight_bps(phase: SummonPhase) -> u32 {
    match phase {
        SummonPhase::CardZoom => 2_500,
        SummonPhase::CircleIgnite => 7_500,
        SummonPhase::HologramRise | SummonPhase::BossRoar => BPS_SCALE,
        SummonPhase::TabletopReturn => 5_000,
        SummonPhase::Completed => 0,
    }
}

/// Clamps a raw burst request by `tier_burst_cap`, `MAX_SINGLE_BURST_PARTICLES`,
/// and the distance LOD band scale factor using overflow-free integer math.
#[must_use]
pub const fn clamp_burst_request_pure(
    requested: u32,
    tier_burst_cap: u32,
    distance_mm: u32,
) -> u32 {
    let band = classify_lod_band_pure(distance_mm);
    let cap_a = if requested < tier_burst_cap {
        requested
    } else {
        tier_burst_cap
    };
    let bounded = if cap_a < MAX_SINGLE_BURST_PARTICLES {
        cap_a
    } else {
        MAX_SINGLE_BURST_PARTICLES
    };
    let scaled = ((bounded as u64) * (band.scale_bps() as u64)) / (BPS_SCALE as u64);
    scaled as u32
}

/// Pure, saturating particle allocation helper preserving `active <= cap` and
/// exact accounting `granted + dropped == requested`.
///
/// Returns `(new_active, granted, dropped)`.
#[must_use]
pub const fn allocate_particles_pure(active: u32, cap: u32, requested: u32) -> (u32, u32, u32) {
    let effective_active = if active < cap { active } else { cap };
    let headroom = cap - effective_active;
    let granted = if requested < headroom {
        requested
    } else {
        headroom
    };
    let dropped = requested - granted;
    let new_active = effective_active + granted;
    (new_active, granted, dropped)
}

/// Pure, saturating particle retirement helper preserving `new_active <= cap`
/// and exact conservation `new_active + actually_retired == active.min(cap)`.
///
/// Returns `(new_active, actually_retired)`.
#[must_use]
pub const fn retire_particles_pure(active: u32, cap: u32, retired: u32) -> (u32, u32) {
    let effective_active = if active < cap { active } else { cap };
    let actually_retired = if retired < effective_active {
        retired
    } else {
        effective_active
    };
    let new_active = effective_active - actually_retired;
    (new_active, actually_retired)
}

/// Deterministic bounded particle budget pool enforcing `active <= cap`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticleBudgetPool {
    tier: VfxQualityTier,
    cap: u32,
    active: u32,
    total_granted: u64,
    total_dropped: u64,
    total_retired: u64,
    culled_bursts: u64,
}

impl ParticleBudgetPool {
    /// Creates a new pool initialized at the default ceiling for `tier`.
    #[must_use]
    pub const fn new(tier: VfxQualityTier) -> Self {
        Self {
            tier,
            cap: tier.particle_cap(),
            active: 0,
            total_granted: 0,
            total_dropped: 0,
            total_retired: 0,
            culled_bursts: 0,
        }
    }

    /// Creates a pool with a custom cap clamped to `tier.particle_cap()`.
    ///
    /// # Errors
    /// Returns [`ParticleBudgetError::ZeroBudgetCap`] when `cap == 0`.
    pub const fn with_custom_cap(
        tier: VfxQualityTier,
        cap: u32,
    ) -> Result<Self, ParticleBudgetError> {
        if cap == 0 {
            return Err(ParticleBudgetError::ZeroBudgetCap);
        }
        let tier_cap = tier.particle_cap();
        let clamped_cap = if cap < tier_cap { cap } else { tier_cap };
        Ok(Self {
            tier,
            cap: clamped_cap,
            active: 0,
            total_granted: 0,
            total_dropped: 0,
            total_retired: 0,
            culled_bursts: 0,
        })
    }

    /// Configured quality tier.
    #[must_use]
    pub const fn tier(&self) -> VfxQualityTier {
        self.tier
    }

    /// Active particle ceiling.
    #[must_use]
    pub const fn cap(&self) -> u32 {
        self.cap
    }

    /// Currently active particle count.
    #[must_use]
    pub const fn active(&self) -> u32 {
        self.active
    }

    /// Remaining particle capacity before exhaustion.
    #[must_use]
    pub const fn headroom(&self) -> u32 {
        self.cap.saturating_sub(self.active)
    }

    /// Cumulative particles granted since creation.
    #[must_use]
    pub const fn total_granted(&self) -> u64 {
        self.total_granted
    }

    /// Cumulative particles dropped due to phase, LOD, or cap clamping.
    #[must_use]
    pub const fn total_dropped(&self) -> u64 {
        self.total_dropped
    }

    /// Cumulative particles retired since creation.
    #[must_use]
    pub const fn total_retired(&self) -> u64 {
        self.total_retired
    }

    /// Count of bursts completely culled by distance or `SummonPhase::Completed`.
    #[must_use]
    pub const fn culled_bursts(&self) -> u64 {
        self.culled_bursts
    }

    /// Checks `active <= cap` and `active + total_retired == total_granted`.
    #[must_use]
    pub const fn is_conserved(&self) -> bool {
        self.active <= self.cap
            && (self.active as u64).saturating_add(self.total_retired) == self.total_granted
    }

    /// Allocates particles for a summon burst after applying tier, distance LOD,
    /// and [`SummonPhase`] weighting.
    ///
    /// # Errors
    /// Returns [`ParticleBudgetError::ZeroBurstRequest`] if `requested == 0` or
    /// [`ParticleBudgetError::BudgetExhausted`] if a non-culled burst hits zero headroom.
    pub fn request_burst(
        &mut self,
        requested: u32,
        distance_mm: u32,
        phase: SummonPhase,
    ) -> Result<BurstAllocationOutcome, ParticleBudgetError> {
        if requested == 0 {
            return Err(ParticleBudgetError::ZeroBurstRequest);
        }
        let lod_band = classify_lod_band_pure(distance_mm.min(MAX_LOD_DISTANCE_MM));
        let lod_clamped = clamp_burst_request_pure(requested, self.tier.burst_cap(), distance_mm);
        let phase_bps = summon_phase_particle_weight_bps(phase);
        let desired = (((lod_clamped as u64) * (phase_bps as u64)) / (BPS_SCALE as u64)) as u32;

        if desired == 0 {
            self.culled_bursts = self.culled_bursts.saturating_add(1);
            self.total_dropped = self.total_dropped.saturating_add(u64::from(requested));
            return Ok(BurstAllocationOutcome {
                lod_band,
                requested,
                granted: 0,
                dropped: requested,
                active_after: self.active,
            });
        }

        if self.active >= self.cap {
            return Err(ParticleBudgetError::BudgetExhausted {
                active: self.active,
                cap: self.cap,
            });
        }

        let (new_active, granted, _) = allocate_particles_pure(self.active, self.cap, desired);
        let total_dropped_this = requested.saturating_sub(granted);
        self.active = new_active;
        self.total_granted = self.total_granted.saturating_add(u64::from(granted));
        self.total_dropped = self
            .total_dropped
            .saturating_add(u64::from(total_dropped_this));

        Ok(BurstAllocationOutcome {
            lod_band,
            requested,
            granted,
            dropped: total_dropped_this,
            active_after: self.active,
        })
    }

    /// Retires up to `count` active particles and returns the exact count retired.
    pub fn retire(&mut self, count: u32) -> u32 {
        let (new_active, actually_retired) = retire_particles_pure(self.active, self.cap, count);
        self.active = new_active;
        self.total_retired = self
            .total_retired
            .saturating_add(u64::from(actually_retired));
        actually_retired
    }

    /// Changes the active quality tier, trimming excess particles into `total_retired`
    /// so `active <= cap` and conservation remain invariant.
    ///
    /// Returns the number of excess particles trimmed.
    pub fn set_tier(&mut self, new_tier: VfxQualityTier) -> u32 {
        let new_cap = new_tier.particle_cap();
        let trimmed = self.active.saturating_sub(new_cap);
        self.tier = new_tier;
        self.cap = new_cap;
        self.active = self.active.saturating_sub(trimmed);
        self.total_retired = self.total_retired.saturating_add(u64::from(trimmed));
        trimmed
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_particle_allocation_and_retirement_invariants() {
        let active: u32 = kani::any();
        let cap: u32 = kani::any();
        let requested: u32 = kani::any();
        let retired: u32 = kani::any();

        let (new_active, granted, dropped) = allocate_particles_pure(active, cap, requested);
        let eff_active = if active < cap { active } else { cap };
        assert!(new_active <= cap);
        assert!(granted <= requested);
        assert!(granted.checked_add(dropped) == Some(requested));
        assert!(new_active == eff_active + granted);
        if active <= cap {
            assert!(new_active >= active);
        }

        let (post_active, actually_retired) = retire_particles_pure(new_active, cap, retired);
        assert!(post_active <= cap);
        assert!(post_active <= new_active);
        assert!(post_active.checked_add(actually_retired) == Some(new_active));
    }

    #[kani::proof]
    fn kani_lod_culling_and_burst_clamp_bounds() {
        let distance_mm: u32 = kani::any();
        let requested: u32 = kani::any();
        let tier_burst_cap: u32 = kani::any();

        let band = classify_lod_band_pure(distance_mm);
        assert!(band.scale_bps() <= BPS_SCALE);
        assert!(band.is_culled() == (distance_mm > LOD_FAR_MAX_MM));

        let clamped = clamp_burst_request_pure(requested, tier_burst_cap, distance_mm);
        assert!(clamped <= requested);
        assert!(clamped <= tier_burst_cap);
        assert!(clamped <= MAX_SINGLE_BURST_PARTICLES);
        if band.is_culled() || requested == 0 || tier_burst_cap == 0 {
            assert!(clamped == 0);
        }
    }
}
