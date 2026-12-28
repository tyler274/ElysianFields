//! Pure-integer 120 Hz XPBD Cosserat hair strand stability, compliance bounds,
//! LOD distance budgeting, and capsule clearance enforcement.
//!
//! Design invariants:
//! - Pure integer arithmetic only (zero floating-point operations).
//! - Deterministic across platforms and `wasm32-unknown-unknown` (zero
//!   `HashMap`, zero `std::time`, zero `rand`).
//! - Zero Bevy dependency and `#![forbid(unsafe_code)]`.
//! - Reuses `crate::math::fnv1a_64` for configuration digests (zero new local
//!   hash helpers).
//! - Two unconditional zero-escape `#[cfg(kani)]` harnesses verify compliance
//!   bounds, LOD monotonicity, particle caps, substep timing, and capsule
//!   clearance non-penetration across full symbolic integer inputs.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::math::fnv1a_64;

/// Fixed simulation tick rate for XPBD Cosserat hair solving (120 Hz).
pub const COSERAT_TICK_HZ: u32 = 120;
/// Duration of one 120 Hz simulation tick in microseconds (`floor(1e6 / 120)`).
pub const COSERAT_STEP_US: u32 = 8_333;
/// Minimum allowed XPBD substeps per 120 Hz tick.
pub const MIN_SUBSTEPS_PER_TICK: u16 = 1;
/// Default XPBD substeps per 120 Hz tick for hero hair (480 Hz effective).
pub const DEFAULT_SUBSTEPS_PER_TICK: u16 = 4;
/// Maximum allowed XPBD substeps per 120 Hz tick (960 Hz effective).
pub const MAX_SUBSTEPS_PER_TICK: u16 = 8;

/// Minimum compliance/damping basis points (`0%`).
pub const MIN_COMPLIANCE_BPS: u16 = 0;
/// Maximum compliance/damping basis points (`100%`).
pub const MAX_COMPLIANCE_BPS: u16 = 10_000;
/// Minimum allowed rest-length stretch cap in basis points (`100%`).
pub const MIN_STRETCH_RATIO_BPS: u16 = 10_000;
/// Maximum allowed rest-length stretch cap in basis points (`115%`).
pub const MAX_ALLOWED_STRETCH_BPS: u16 = 11_500;
/// Default rest-length stretch cap in basis points (`105%`).
pub const DEFAULT_STRETCH_RATIO_BPS: u16 = 10_500;

/// Maximum simulated Cosserat guide strands across a single active scene budget.
pub const MAX_GLOBAL_STRAND_BUDGET: u32 = 4_096;
/// Minimum supported hero master guide budget when active.
pub const MIN_MASTER_GUIDE_BUDGET: u32 = 1;
/// Default hero master guide budget (matches `DEFAULT_MASTER_GUIDE_COUNT`).
pub const DEFAULT_MASTER_GUIDE_BUDGET: u32 = 592;
/// Maximum hero master guide budget (matches `MAX_MASTER_GUIDE_COUNT`).
pub const MAX_MASTER_GUIDE_BUDGET: u32 = 605;

/// Minimum segments per simulated Cosserat strand.
pub const MIN_SEGMENTS_PER_STRAND: u16 = 2;
/// Default segments per simulated hero Cosserat strand.
pub const DEFAULT_SEGMENTS_PER_STRAND: u16 = 16;
/// Maximum segments per simulated Cosserat strand.
pub const MAX_SEGMENTS_PER_STRAND: u16 = 32;
/// Hard particle cap per groom (`strands * (segments + 1)`).
pub const MAX_PARTICLES_PER_GROOM: u32 = 20_000;

/// Minimum safety clearance outside a head/body collision capsule (`0.5 mm`).
pub const MIN_CAPSULE_CLEARANCE_UM: u32 = 500;
/// Default safety clearance outside a head/body collision capsule (`2.0 mm`).
pub const DEFAULT_CAPSULE_CLEARANCE_UM: u32 = 2_000;
/// Maximum safety clearance outside a head/body collision capsule (`50.0 mm`).
pub const MAX_CAPSULE_CLEARANCE_UM: u32 = 50_000;
/// Maximum supported collision capsule radius (`2.0 m` in micrometers).
pub const MAX_CAPSULE_RADIUS_UM: u32 = 2_000_000;

/// Default maximum distance for `HeroLod0` simulation (`3.0 m`).
pub const DEFAULT_LOD0_MAX_DIST_MM: u32 = 3_000;
/// Default maximum distance for `MidLod1` simulation (`10.0 m`).
pub const DEFAULT_LOD1_MAX_DIST_MM: u32 = 10_000;
/// Default maximum distance for `FarLod2` simulation (`25.0 m`).
pub const DEFAULT_LOD2_MAX_DIST_MM: u32 = 25_000;
/// Hard upper bound for LOD distance thresholds (`200.0 m`).
pub const MAX_LOD_DISTANCE_MM: u32 = 200_000;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const STRAND_STABILITY_KANI_HARNESS_COUNT: usize = 2;

/// Simulation LOD tier selected purely from camera distance in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HairSimLodTier {
    /// Full hero Cosserat simulation with twist constraints.
    HeroLod0,
    /// Reduced strand/segment/substep simulation for mid-ground characters.
    MidLod1,
    /// Minimal coarse guide simulation for far background characters.
    FarLod2,
    /// Simulation suspended beyond draw/sim horizon.
    Culled,
}

/// Errors produced when validating a Cosserat hair budget or clearance query.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CosseratBudgetError {
    #[error("tick rate must be {expected} Hz, got {got} Hz")]
    InvalidTickHz { got: u32, expected: u32 },
    #[error(
        "substeps per tick {got} out of allowed range [{MIN_SUBSTEPS_PER_TICK}, {MAX_SUBSTEPS_PER_TICK}]"
    )]
    SubstepsOutOfRange { got: u16 },
    #[error("strand count {strands} exceeds cap {max_strands}")]
    StrandCapExceeded { strands: u32, max_strands: u32 },
    #[error("master guide budget {got} exceeds max {MAX_MASTER_GUIDE_BUDGET}")]
    MasterGuideCapExceeded { got: u32 },
    #[error(
        "segments per strand {segments} out of range [{MIN_SEGMENTS_PER_STRAND}, {MAX_SEGMENTS_PER_STRAND}]"
    )]
    SegmentCountOutOfRange { segments: u16 },
    #[error("particle count {particles} exceeds groom budget {max_particles}")]
    ParticleBudgetExceeded { particles: u32, max_particles: u32 },
    #[error("compliance field '{field}' value {got} bps exceeds {MAX_COMPLIANCE_BPS} bps")]
    ComplianceOutOfRange { field: &'static str, got: u16 },
    #[error("damping value {got} bps exceeds {MAX_COMPLIANCE_BPS} bps")]
    DampingOutOfRange { got: u16 },
    #[error(
        "stretch ratio cap {got} bps out of range [{MIN_STRETCH_RATIO_BPS}, {MAX_ALLOWED_STRETCH_BPS}]"
    )]
    StretchRatioOutOfRange { got: u16 },
    #[error(
        "capsule clearance {got_um} um out of range [{MIN_CAPSULE_CLEARANCE_UM}, {MAX_CAPSULE_CLEARANCE_UM}]"
    )]
    ClearanceOutOfRange { got_um: u32 },
    #[error("capsule radius {radius_um} um exceeds max {MAX_CAPSULE_RADIUS_UM} um")]
    CapsuleRadiusOutOfRange { radius_um: u32 },
    #[error(
        "LOD distance thresholds must satisfy 0 <= lod0 ({lod0_mm}) <= lod1 ({lod1_mm}) <= lod2 ({lod2_mm}) <= {MAX_LOD_DISTANCE_MM}"
    )]
    InvalidLodThresholds {
        lod0_mm: u32,
        lod1_mm: u32,
        lod2_mm: u32,
    },
}

/// Clamps a basis-point compliance or damping value into `0..=10_000`.
#[must_use]
pub const fn clamp_compliance_bps(raw_bps: u16) -> u16 {
    if raw_bps > MAX_COMPLIANCE_BPS {
        MAX_COMPLIANCE_BPS
    } else {
        raw_bps
    }
}

/// Converts a compliance value in basis points into complementary stiffness bps.
///
/// Guarantees `clamp_compliance_bps(raw) + effective_stiffness_bps(raw) == 10_000`.
#[must_use]
pub const fn effective_stiffness_bps(raw_compliance_bps: u16) -> u16 {
    MAX_COMPLIANCE_BPS - clamp_compliance_bps(raw_compliance_bps)
}

/// Clamps XPBD substeps per 120 Hz tick into `MIN_SUBSTEPS_PER_TICK..=MAX_SUBSTEPS_PER_TICK`.
#[must_use]
pub const fn clamp_substeps(raw_substeps: u16) -> u16 {
    if raw_substeps < MIN_SUBSTEPS_PER_TICK {
        MIN_SUBSTEPS_PER_TICK
    } else if raw_substeps > MAX_SUBSTEPS_PER_TICK {
        MAX_SUBSTEPS_PER_TICK
    } else {
        raw_substeps
    }
}

/// Returns the integer microsecond duration of each XPBD substep at 120 Hz.
#[must_use]
pub const fn substep_dt_us(raw_substeps: u16) -> u32 {
    COSERAT_STEP_US / clamp_substeps(raw_substeps) as u32
}

/// Clamps rest-length stretch cap basis points into `10_000..=11_500`.
#[must_use]
pub const fn clamp_stretch_ratio_bps(raw_bps: u16) -> u16 {
    if raw_bps < MIN_STRETCH_RATIO_BPS {
        MIN_STRETCH_RATIO_BPS
    } else if raw_bps > MAX_ALLOWED_STRETCH_BPS {
        MAX_ALLOWED_STRETCH_BPS
    } else {
        raw_bps
    }
}

/// Clamps requested clearance in micrometers into `[MIN_CAPSULE_CLEARANCE_UM, MAX_CAPSULE_CLEARANCE_UM]`.
#[must_use]
pub const fn clamp_clearance_um(raw_um: u32) -> u32 {
    if raw_um < MIN_CAPSULE_CLEARANCE_UM {
        MIN_CAPSULE_CLEARANCE_UM
    } else if raw_um > MAX_CAPSULE_CLEARANCE_UM {
        MAX_CAPSULE_CLEARANCE_UM
    } else {
        raw_um
    }
}

/// Clamps a collision capsule radius in micrometers into `[0, MAX_CAPSULE_RADIUS_UM]`.
#[must_use]
pub const fn clamp_capsule_radius_um(raw_um: u32) -> u32 {
    if raw_um > MAX_CAPSULE_RADIUS_UM {
        MAX_CAPSULE_RADIUS_UM
    } else {
        raw_um
    }
}

/// Computes total simulated particles (`strands * (segments + 1)`) using
/// saturating integer math.
#[must_use]
pub const fn compute_particle_count(strands: u32, segments_per_strand: u16) -> u32 {
    if strands == 0 || segments_per_strand == 0 {
        return 0;
    }
    strands.saturating_mul((segments_per_strand as u32).saturating_add(1))
}

/// Exact integer floor square root of a `u128` via bit-by-bit restoring root.
///
/// Overflow-free for all `u128` values, returning `r` such that
/// `r * r <= n < (r + 1) * (r + 1)`.
#[must_use]
pub const fn isqrt_u128(n: u128) -> u64 {
    let mut rem = n;
    let mut root: u128 = 0;
    let mut bit: u128 = 1u128 << 126;
    while bit > rem {
        bit >>= 2;
    }
    while bit != 0 {
        if rem >= root + bit {
            rem -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    root as u64
}

/// XPBD Cosserat constraint compliance and velocity damping in basis points (`0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosseratComplianceConfig {
    /// Distance/stretch compliance (`0` = inextensible, `10_000` = fully soft).
    pub stretch_bps: u16,
    /// Bending compliance for Cosserat Darboux vector constraints.
    pub bend_bps: u16,
    /// Twist/torsion compliance for rod orientation quaternions.
    pub twist_bps: u16,
    /// Long-range root tether compliance preventing runaway elongation.
    pub tether_bps: u16,
    /// Per-substep velocity damping in basis points.
    pub damping_bps: u16,
}

impl Default for CosseratComplianceConfig {
    fn default() -> Self {
        Self {
            stretch_bps: 150,
            bend_bps: 1_200,
            twist_bps: 2_500,
            tether_bps: 300,
            damping_bps: 850,
        }
    }
}

impl CosseratComplianceConfig {
    /// Validates that every compliance and damping field lies within `0..=10_000` bps.
    pub const fn validate(&self) -> Result<(), CosseratBudgetError> {
        if self.stretch_bps > MAX_COMPLIANCE_BPS {
            return Err(CosseratBudgetError::ComplianceOutOfRange {
                field: "stretch_bps",
                got: self.stretch_bps,
            });
        }
        if self.bend_bps > MAX_COMPLIANCE_BPS {
            return Err(CosseratBudgetError::ComplianceOutOfRange {
                field: "bend_bps",
                got: self.bend_bps,
            });
        }
        if self.twist_bps > MAX_COMPLIANCE_BPS {
            return Err(CosseratBudgetError::ComplianceOutOfRange {
                field: "twist_bps",
                got: self.twist_bps,
            });
        }
        if self.tether_bps > MAX_COMPLIANCE_BPS {
            return Err(CosseratBudgetError::ComplianceOutOfRange {
                field: "tether_bps",
                got: self.tether_bps,
            });
        }
        if self.damping_bps > MAX_COMPLIANCE_BPS {
            return Err(CosseratBudgetError::DampingOutOfRange {
                got: self.damping_bps,
            });
        }
        Ok(())
    }

    /// Returns a copy with all basis-point values clamped into `0..=10_000`.
    #[must_use]
    pub const fn sanitized(&self) -> Self {
        Self {
            stretch_bps: clamp_compliance_bps(self.stretch_bps),
            bend_bps: clamp_compliance_bps(self.bend_bps),
            twist_bps: clamp_compliance_bps(self.twist_bps),
            tether_bps: clamp_compliance_bps(self.tether_bps),
            damping_bps: clamp_compliance_bps(self.damping_bps),
        }
    }
}

/// Camera-distance thresholds (in millimeters) partitioning hair simulation LOD tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LodDistanceThresholds {
    /// Distances `<= lod0_max_mm` select `HeroLod0`.
    pub lod0_max_mm: u32,
    /// Distances in `(lod0_max_mm, lod1_max_mm]` select `MidLod1`.
    pub lod1_max_mm: u32,
    /// Distances in `(lod1_max_mm, lod2_max_mm]` select `FarLod2`; beyond is `Culled`.
    pub lod2_max_mm: u32,
}

impl Default for LodDistanceThresholds {
    fn default() -> Self {
        Self {
            lod0_max_mm: DEFAULT_LOD0_MAX_DIST_MM,
            lod1_max_mm: DEFAULT_LOD1_MAX_DIST_MM,
            lod2_max_mm: DEFAULT_LOD2_MAX_DIST_MM,
        }
    }
}

impl LodDistanceThresholds {
    /// Validates monotonic ordering and upper distance bound.
    pub const fn validate(&self) -> Result<(), CosseratBudgetError> {
        if self.lod0_max_mm > self.lod1_max_mm
            || self.lod1_max_mm > self.lod2_max_mm
            || self.lod2_max_mm > MAX_LOD_DISTANCE_MM
        {
            return Err(CosseratBudgetError::InvalidLodThresholds {
                lod0_mm: self.lod0_max_mm,
                lod1_mm: self.lod1_max_mm,
                lod2_mm: self.lod2_max_mm,
            });
        }
        Ok(())
    }

    /// Returns monotonically ordered thresholds clamped to `MAX_LOD_DISTANCE_MM`.
    #[must_use]
    pub const fn sanitized(&self) -> Self {
        let lod0 = if self.lod0_max_mm > MAX_LOD_DISTANCE_MM {
            MAX_LOD_DISTANCE_MM
        } else {
            self.lod0_max_mm
        };
        let raw1 = if self.lod1_max_mm > MAX_LOD_DISTANCE_MM {
            MAX_LOD_DISTANCE_MM
        } else {
            self.lod1_max_mm
        };
        let lod1 = if raw1 < lod0 { lod0 } else { raw1 };
        let raw2 = if self.lod2_max_mm > MAX_LOD_DISTANCE_MM {
            MAX_LOD_DISTANCE_MM
        } else {
            self.lod2_max_mm
        };
        let lod2 = if raw2 < lod1 { lod1 } else { raw2 };
        Self {
            lod0_max_mm: lod0,
            lod1_max_mm: lod1,
            lod2_max_mm: lod2,
        }
    }

    /// Classifies a camera distance (in millimeters) into a `HairSimLodTier`.
    #[must_use]
    pub const fn classify_distance(&self, distance_mm: u32) -> HairSimLodTier {
        let t = self.sanitized();
        if distance_mm <= t.lod0_max_mm {
            HairSimLodTier::HeroLod0
        } else if distance_mm <= t.lod1_max_mm {
            HairSimLodTier::MidLod1
        } else if distance_mm <= t.lod2_max_mm {
            HairSimLodTier::FarLod2
        } else {
            HairSimLodTier::Culled
        }
    }
}

/// Active strand/segment/substep simulation budget for one LOD tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HairLodBudget {
    pub tier: HairSimLodTier,
    pub max_strands: u32,
    pub max_segments_per_strand: u16,
    pub substeps_per_tick: u16,
    pub enable_twist_constraints: bool,
}

impl HairLodBudget {
    /// Returns the worst-case particle count for this LOD tier.
    #[must_use]
    pub const fn total_particles(&self) -> u32 {
        compute_particle_count(self.max_strands, self.max_segments_per_strand)
    }

    /// Builds a clamped LOD budget guaranteed to respect global strand, segment,
    /// substep, and particle caps.
    #[must_use]
    pub const fn from_tier(
        tier: HairSimLodTier,
        hero_strands: u32,
        hero_segments: u16,
        hero_substeps: u16,
    ) -> Self {
        let base_strands = if hero_strands > MAX_GLOBAL_STRAND_BUDGET {
            MAX_GLOBAL_STRAND_BUDGET
        } else {
            hero_strands
        };
        let base_segments = if hero_segments > MAX_SEGMENTS_PER_STRAND {
            MAX_SEGMENTS_PER_STRAND
        } else if hero_segments < MIN_SEGMENTS_PER_STRAND {
            MIN_SEGMENTS_PER_STRAND
        } else {
            hero_segments
        };
        let base_substeps = clamp_substeps(hero_substeps);

        let hero_strands_capped =
            cap_strands_for_particle_budget(base_strands, base_segments, MAX_PARTICLES_PER_GROOM);

        let (raw_strands, raw_segments, raw_substeps, twist) = match tier {
            HairSimLodTier::HeroLod0 => (hero_strands_capped, base_segments, base_substeps, true),
            HairSimLodTier::MidLod1 => (
                hero_strands_capped / 2,
                if base_segments / 2 < MIN_SEGMENTS_PER_STRAND {
                    MIN_SEGMENTS_PER_STRAND
                } else {
                    base_segments / 2
                },
                if base_substeps / 2 < MIN_SUBSTEPS_PER_TICK {
                    MIN_SUBSTEPS_PER_TICK
                } else {
                    base_substeps / 2
                },
                false,
            ),
            HairSimLodTier::FarLod2 => (
                hero_strands_capped / 4,
                if base_segments / 4 < MIN_SEGMENTS_PER_STRAND {
                    MIN_SEGMENTS_PER_STRAND
                } else {
                    base_segments / 4
                },
                MIN_SUBSTEPS_PER_TICK,
                false,
            ),
            HairSimLodTier::Culled => (0, 0, MIN_SUBSTEPS_PER_TICK, false),
        };

        let clamped_strands =
            cap_strands_for_particle_budget(raw_strands, raw_segments, MAX_PARTICLES_PER_GROOM);

        Self {
            tier,
            max_strands: clamped_strands,
            max_segments_per_strand: raw_segments,
            substeps_per_tick: raw_substeps,
            enable_twist_constraints: twist,
        }
    }
}

/// Caps strand count so `strands * (segments + 1) <= max_particles`.
#[must_use]
pub const fn cap_strands_for_particle_budget(
    strands: u32,
    segments_per_strand: u16,
    max_particles: u32,
) -> u32 {
    if strands == 0 || segments_per_strand == 0 || max_particles == 0 {
        return 0;
    }
    let particles_per_strand = (segments_per_strand as u32).saturating_add(1);
    let max_strands = max_particles / particles_per_strand;
    if strands > max_strands {
        max_strands
    } else {
        strands
    }
}

/// Top-level validated configuration governing 120 Hz XPBD Cosserat hair stability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosseratStrandBudgetConfig {
    pub tick_hz: u32,
    pub max_global_strands: u32,
    pub max_master_guides: u32,
    pub max_segments_per_strand: u16,
    pub max_particles_per_groom: u32,
    pub substeps_per_tick: u16,
    pub min_capsule_clearance_um: u32,
    pub max_stretch_ratio_bps: u16,
    pub compliance: CosseratComplianceConfig,
    pub lod_thresholds: LodDistanceThresholds,
}

impl Default for CosseratStrandBudgetConfig {
    fn default() -> Self {
        Self {
            tick_hz: COSERAT_TICK_HZ,
            max_global_strands: MAX_GLOBAL_STRAND_BUDGET,
            max_master_guides: DEFAULT_MASTER_GUIDE_BUDGET,
            max_segments_per_strand: DEFAULT_SEGMENTS_PER_STRAND,
            max_particles_per_groom: MAX_PARTICLES_PER_GROOM,
            substeps_per_tick: DEFAULT_SUBSTEPS_PER_TICK,
            min_capsule_clearance_um: DEFAULT_CAPSULE_CLEARANCE_UM,
            max_stretch_ratio_bps: DEFAULT_STRETCH_RATIO_BPS,
            compliance: CosseratComplianceConfig::default(),
            lod_thresholds: LodDistanceThresholds::default(),
        }
    }
}

impl CosseratStrandBudgetConfig {
    /// Strictly validates all stability, budget, compliance, and LOD bounds.
    pub const fn validate(&self) -> Result<(), CosseratBudgetError> {
        if self.tick_hz != COSERAT_TICK_HZ {
            return Err(CosseratBudgetError::InvalidTickHz {
                got: self.tick_hz,
                expected: COSERAT_TICK_HZ,
            });
        }
        if self.substeps_per_tick < MIN_SUBSTEPS_PER_TICK
            || self.substeps_per_tick > MAX_SUBSTEPS_PER_TICK
        {
            return Err(CosseratBudgetError::SubstepsOutOfRange {
                got: self.substeps_per_tick,
            });
        }
        if self.max_global_strands > MAX_GLOBAL_STRAND_BUDGET {
            return Err(CosseratBudgetError::StrandCapExceeded {
                strands: self.max_global_strands,
                max_strands: MAX_GLOBAL_STRAND_BUDGET,
            });
        }
        if self.max_master_guides > MAX_MASTER_GUIDE_BUDGET {
            return Err(CosseratBudgetError::MasterGuideCapExceeded {
                got: self.max_master_guides,
            });
        }
        if self.max_segments_per_strand < MIN_SEGMENTS_PER_STRAND
            || self.max_segments_per_strand > MAX_SEGMENTS_PER_STRAND
        {
            return Err(CosseratBudgetError::SegmentCountOutOfRange {
                segments: self.max_segments_per_strand,
            });
        }
        if self.max_particles_per_groom > MAX_PARTICLES_PER_GROOM {
            return Err(CosseratBudgetError::ParticleBudgetExceeded {
                particles: self.max_particles_per_groom,
                max_particles: MAX_PARTICLES_PER_GROOM,
            });
        }
        if self.min_capsule_clearance_um < MIN_CAPSULE_CLEARANCE_UM
            || self.min_capsule_clearance_um > MAX_CAPSULE_CLEARANCE_UM
        {
            return Err(CosseratBudgetError::ClearanceOutOfRange {
                got_um: self.min_capsule_clearance_um,
            });
        }
        if self.max_stretch_ratio_bps < MIN_STRETCH_RATIO_BPS
            || self.max_stretch_ratio_bps > MAX_ALLOWED_STRETCH_BPS
        {
            return Err(CosseratBudgetError::StretchRatioOutOfRange {
                got: self.max_stretch_ratio_bps,
            });
        }
        if let Err(err) = self.compliance.validate() {
            return Err(err);
        }
        if let Err(err) = self.lod_thresholds.validate() {
            return Err(err);
        }
        Ok(())
    }

    /// Returns a clamped configuration guaranteed to pass `validate()`.
    #[must_use]
    pub const fn sanitized(&self) -> Self {
        let max_global_strands = if self.max_global_strands > MAX_GLOBAL_STRAND_BUDGET {
            MAX_GLOBAL_STRAND_BUDGET
        } else {
            self.max_global_strands
        };
        let max_master_guides = if self.max_master_guides > MAX_MASTER_GUIDE_BUDGET {
            MAX_MASTER_GUIDE_BUDGET
        } else {
            self.max_master_guides
        };
        let max_segments_per_strand = if self.max_segments_per_strand < MIN_SEGMENTS_PER_STRAND {
            MIN_SEGMENTS_PER_STRAND
        } else if self.max_segments_per_strand > MAX_SEGMENTS_PER_STRAND {
            MAX_SEGMENTS_PER_STRAND
        } else {
            self.max_segments_per_strand
        };
        let max_particles_per_groom = if self.max_particles_per_groom > MAX_PARTICLES_PER_GROOM {
            MAX_PARTICLES_PER_GROOM
        } else {
            self.max_particles_per_groom
        };

        Self {
            tick_hz: COSERAT_TICK_HZ,
            max_global_strands,
            max_master_guides,
            max_segments_per_strand,
            max_particles_per_groom,
            substeps_per_tick: clamp_substeps(self.substeps_per_tick),
            min_capsule_clearance_um: clamp_clearance_um(self.min_capsule_clearance_um),
            max_stretch_ratio_bps: clamp_stretch_ratio_bps(self.max_stretch_ratio_bps),
            compliance: self.compliance.sanitized(),
            lod_thresholds: self.lod_thresholds.sanitized(),
        }
    }

    /// Resolves the active `HairLodBudget` for a groom at `distance_mm`.
    #[must_use]
    pub const fn budget_for_distance(&self, distance_mm: u32) -> HairLodBudget {
        let cfg = self.sanitized();
        let tier = cfg.lod_thresholds.classify_distance(distance_mm);
        let hero_strands = cap_strands_for_particle_budget(
            cfg.max_master_guides,
            cfg.max_segments_per_strand,
            cfg.max_particles_per_groom,
        );
        HairLodBudget::from_tier(
            tier,
            hero_strands,
            cfg.max_segments_per_strand,
            cfg.substeps_per_tick,
        )
    }

    /// Evaluates whether a requested strand/segment allocation fits within the
    /// active budget and returns clamped fallback dimensions.
    #[must_use]
    pub const fn check_groom_allocation(
        &self,
        requested_strands: u32,
        requested_segments: u16,
    ) -> HairParticleBudgetCheck {
        let cfg = self.sanitized();
        let effective_segments = if requested_segments > cfg.max_segments_per_strand {
            cfg.max_segments_per_strand
        } else if requested_segments < MIN_SEGMENTS_PER_STRAND {
            MIN_SEGMENTS_PER_STRAND
        } else {
            requested_segments
        };
        let strand_cap = if cfg.max_global_strands < cfg.max_master_guides {
            cfg.max_global_strands
        } else {
            cfg.max_master_guides
        };
        let capped_by_strands = if requested_strands > strand_cap {
            strand_cap
        } else {
            requested_strands
        };
        let effective_strands = cap_strands_for_particle_budget(
            capped_by_strands,
            effective_segments,
            cfg.max_particles_per_groom,
        );
        let requested_particles = compute_particle_count(requested_strands, requested_segments);
        let within_budget = requested_strands <= strand_cap
            && requested_segments >= MIN_SEGMENTS_PER_STRAND
            && requested_segments <= cfg.max_segments_per_strand
            && requested_particles <= cfg.max_particles_per_groom;

        HairParticleBudgetCheck {
            requested_strands,
            requested_segments,
            requested_particles,
            effective_strands,
            effective_segments,
            effective_particles: compute_particle_count(effective_strands, effective_segments),
            within_budget,
        }
    }

    /// Computes a deterministic 64-bit digest reusing `crate::math::fnv1a_64`.
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut buf = [0u8; 48];
        buf[0..4].copy_from_slice(&self.tick_hz.to_le_bytes());
        buf[4..8].copy_from_slice(&self.max_global_strands.to_le_bytes());
        buf[8..12].copy_from_slice(&self.max_master_guides.to_le_bytes());
        buf[12..14].copy_from_slice(&self.max_segments_per_strand.to_le_bytes());
        buf[14..18].copy_from_slice(&self.max_particles_per_groom.to_le_bytes());
        buf[18..20].copy_from_slice(&self.substeps_per_tick.to_le_bytes());
        buf[20..24].copy_from_slice(&self.min_capsule_clearance_um.to_le_bytes());
        buf[24..26].copy_from_slice(&self.max_stretch_ratio_bps.to_le_bytes());
        buf[26..28].copy_from_slice(&self.compliance.stretch_bps.to_le_bytes());
        buf[28..30].copy_from_slice(&self.compliance.bend_bps.to_le_bytes());
        buf[30..32].copy_from_slice(&self.compliance.twist_bps.to_le_bytes());
        buf[32..34].copy_from_slice(&self.compliance.tether_bps.to_le_bytes());
        buf[34..36].copy_from_slice(&self.compliance.damping_bps.to_le_bytes());
        buf[36..40].copy_from_slice(&self.lod_thresholds.lod0_max_mm.to_le_bytes());
        buf[40..44].copy_from_slice(&self.lod_thresholds.lod1_max_mm.to_le_bytes());
        buf[44..48].copy_from_slice(&self.lod_thresholds.lod2_max_mm.to_le_bytes());
        fnv1a_64(&buf)
    }
}

/// Result of checking a requested groom allocation against budget caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HairParticleBudgetCheck {
    pub requested_strands: u32,
    pub requested_segments: u16,
    pub requested_particles: u32,
    pub effective_strands: u32,
    pub effective_segments: u16,
    pub effective_particles: u32,
    pub within_budget: bool,
}

/// Pure-integer 3D point in micrometers (`1 mm = 1_000 um`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point3Um {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// Pure-integer collision capsule segment defined by endpoints and radius in micrometers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapsuleSegmentUm {
    pub a: Point3Um,
    pub b: Point3Um,
    pub radius_um: u32,
}

/// Result of enforcing radial clearance outside a collision capsule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapsuleClearanceProjection {
    pub clamped_radius_um: u32,
    pub clamped_min_clearance_um: u32,
    pub required_dist_um: u32,
    pub projected_dist_um: u32,
    pub pushed_um: u32,
    pub signed_clearance_um: u32,
    pub violated_before_projection: bool,
}

/// Enforces non-penetration along the radial axis from a capsule spine.
///
/// Always clamps `capsule_radius_um` and `min_clearance_um` into safe bounded
/// ranges so `signed_clearance_um >= clamped_min_clearance_um` holds
/// unconditionally with zero arithmetic overflow.
#[must_use]
pub const fn enforce_radial_clearance_um(
    dist_from_axis_um: u32,
    capsule_radius_um: u32,
    min_clearance_um: u32,
) -> CapsuleClearanceProjection {
    let clamped_radius_um = clamp_capsule_radius_um(capsule_radius_um);
    let clamped_min_clearance_um = clamp_clearance_um(min_clearance_um);
    let required_dist_um = clamped_radius_um + clamped_min_clearance_um;
    let violated_before_projection = dist_from_axis_um < required_dist_um;
    let projected_dist_um = if violated_before_projection {
        required_dist_um
    } else {
        dist_from_axis_um
    };
    let pushed_um = projected_dist_um - dist_from_axis_um;
    let signed_clearance_um = projected_dist_um - clamped_radius_um;

    CapsuleClearanceProjection {
        clamped_radius_um,
        clamped_min_clearance_um,
        required_dist_um,
        projected_dist_um,
        pushed_um,
        signed_clearance_um,
        violated_before_projection,
    }
}

/// Computes the integer distance (in micrometers) from `point` to the closest
/// point on segment `[capsule.a, capsule.b]` using overflow-free `i128` math.
#[must_use]
pub const fn point_to_segment_distance_um(point: Point3Um, capsule: CapsuleSegmentUm) -> u32 {
    let ax = capsule.a.x as i128;
    let ay = capsule.a.y as i128;
    let az = capsule.a.z as i128;
    let abx = capsule.b.x as i128 - ax;
    let aby = capsule.b.y as i128 - ay;
    let abz = capsule.b.z as i128 - az;
    let apx = point.x as i128 - ax;
    let apy = point.y as i128 - ay;
    let apz = point.z as i128 - az;

    let ab_len_sq = abx * abx + aby * aby + abz * abz;
    let (cx, cy, cz) = if ab_len_sq == 0 {
        (ax, ay, az)
    } else {
        let raw_dot = apx * abx + apy * aby + apz * abz;
        let t_num = if raw_dot < 0 {
            0
        } else if raw_dot > ab_len_sq {
            ab_len_sq
        } else {
            raw_dot
        };
        (
            ax + (abx * t_num) / ab_len_sq,
            ay + (aby * t_num) / ab_len_sq,
            az + (abz * t_num) / ab_len_sq,
        )
    };

    let dx = point.x as i128 - cx;
    let dy = point.y as i128 - cy;
    let dz = point.z as i128 - cz;
    let dist_sq = (dx * dx + dy * dy + dz * dz) as u128;
    let dist = isqrt_u128(dist_sq);
    if dist > u32::MAX as u64 {
        u32::MAX
    } else {
        dist as u32
    }
}

/// Evaluates 3D capsule clearance for a hair particle in micrometers.
pub const fn evaluate_capsule_clearance_3d_um(
    point: Point3Um,
    capsule: CapsuleSegmentUm,
    min_clearance_um: u32,
) -> Result<CapsuleClearanceProjection, CosseratBudgetError> {
    if capsule.radius_um > MAX_CAPSULE_RADIUS_UM {
        return Err(CosseratBudgetError::CapsuleRadiusOutOfRange {
            radius_um: capsule.radius_um,
        });
    }
    if min_clearance_um < MIN_CAPSULE_CLEARANCE_UM || min_clearance_um > MAX_CAPSULE_CLEARANCE_UM {
        return Err(CosseratBudgetError::ClearanceOutOfRange {
            got_um: min_clearance_um,
        });
    }
    let dist_um = point_to_segment_distance_um(point, capsule);
    Ok(enforce_radial_clearance_um(
        dist_um,
        capsule.radius_um,
        min_clearance_um,
    ))
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves compliance bounds (`0..=10_000` bps), complementary stiffness,
    /// global strand/segment/substep/particle caps, and LOD monotonicity
    /// across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_compliance_and_lod_budget_bounds() {
        let stretch: u16 = kani::any();
        let bend: u16 = kani::any();
        let twist: u16 = kani::any();
        let tether: u16 = kani::any();
        let damping: u16 = kani::any();
        let raw_strands: u32 = kani::any();
        let raw_segments: u16 = kani::any();
        let raw_substeps: u16 = kani::any();
        let distance_mm: u32 = kani::any();

        let compliance = CosseratComplianceConfig {
            stretch_bps: stretch,
            bend_bps: bend,
            twist_bps: twist,
            tether_bps: tether,
            damping_bps: damping,
        }
        .sanitized();

        assert!(compliance.stretch_bps <= MAX_COMPLIANCE_BPS);
        assert!(compliance.bend_bps <= MAX_COMPLIANCE_BPS);
        assert!(compliance.twist_bps <= MAX_COMPLIANCE_BPS);
        assert!(compliance.tether_bps <= MAX_COMPLIANCE_BPS);
        assert!(compliance.damping_bps <= MAX_COMPLIANCE_BPS);
        assert!(compliance.stretch_bps + effective_stiffness_bps(stretch) == MAX_COMPLIANCE_BPS);

        let lod0 = HairLodBudget::from_tier(
            HairSimLodTier::HeroLod0,
            raw_strands,
            raw_segments,
            raw_substeps,
        );
        let lod1 = HairLodBudget::from_tier(
            HairSimLodTier::MidLod1,
            raw_strands,
            raw_segments,
            raw_substeps,
        );
        let lod2 = HairLodBudget::from_tier(
            HairSimLodTier::FarLod2,
            raw_strands,
            raw_segments,
            raw_substeps,
        );
        let culled = HairLodBudget::from_tier(
            HairSimLodTier::Culled,
            raw_strands,
            raw_segments,
            raw_substeps,
        );

        assert!(lod0.max_strands <= MAX_GLOBAL_STRAND_BUDGET);
        assert!(lod0.max_segments_per_strand <= MAX_SEGMENTS_PER_STRAND);
        assert!(lod0.substeps_per_tick >= MIN_SUBSTEPS_PER_TICK);
        assert!(lod0.substeps_per_tick <= MAX_SUBSTEPS_PER_TICK);
        assert!(lod0.total_particles() <= MAX_PARTICLES_PER_GROOM);
        assert!(lod1.total_particles() <= MAX_PARTICLES_PER_GROOM);
        assert!(lod2.total_particles() <= MAX_PARTICLES_PER_GROOM);
        assert!(culled.max_strands == 0 && culled.total_particles() == 0);

        assert!(lod0.max_strands >= lod1.max_strands);
        assert!(lod1.max_strands >= lod2.max_strands);
        assert!(lod2.max_strands >= culled.max_strands);
        assert!(lod0.max_segments_per_strand >= lod1.max_segments_per_strand);
        assert!(lod1.max_segments_per_strand >= lod2.max_segments_per_strand);
        assert!(lod2.max_segments_per_strand >= culled.max_segments_per_strand);
        assert!(lod0.substeps_per_tick >= lod1.substeps_per_tick);
        assert!(lod1.substeps_per_tick >= lod2.substeps_per_tick);
        assert!(lod2.substeps_per_tick >= culled.substeps_per_tick);

        let thresholds = LodDistanceThresholds::default();
        let active_tier = thresholds.classify_distance(distance_mm);
        if distance_mm <= thresholds.lod0_max_mm {
            assert!(active_tier == HairSimLodTier::HeroLod0);
        } else if distance_mm <= thresholds.lod1_max_mm {
            assert!(active_tier == HairSimLodTier::MidLod1);
        } else if distance_mm <= thresholds.lod2_max_mm {
            assert!(active_tier == HairSimLodTier::FarLod2);
        } else {
            assert!(active_tier == HairSimLodTier::Culled);
        }
    }

    /// Proves capsule radial clearance non-penetration, substep timing bounds,
    /// and stretch-ratio clamping across all symbolic inputs with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_capsule_clearance_and_step_budget_non_penetration() {
        let dist_um: u32 = kani::any();
        let radius_um: u32 = kani::any();
        let min_clearance_um: u32 = kani::any();
        let raw_substeps: u16 = kani::any();
        let raw_stretch_bps: u16 = kani::any();

        let proj = enforce_radial_clearance_um(dist_um, radius_um, min_clearance_um);
        assert!(proj.clamped_radius_um <= MAX_CAPSULE_RADIUS_UM);
        assert!(proj.clamped_min_clearance_um >= MIN_CAPSULE_CLEARANCE_UM);
        assert!(proj.clamped_min_clearance_um <= MAX_CAPSULE_CLEARANCE_UM);
        assert!(proj.projected_dist_um >= proj.required_dist_um);
        assert!(proj.signed_clearance_um >= proj.clamped_min_clearance_um);
        assert!(proj.projected_dist_um == dist_um + proj.pushed_um);
        if dist_um >= proj.required_dist_um {
            assert!(!proj.violated_before_projection);
            assert!(proj.pushed_um == 0);
        } else {
            assert!(proj.violated_before_projection);
            assert!(proj.pushed_um > 0);
        }

        let substeps = clamp_substeps(raw_substeps);
        let dt_us = substep_dt_us(raw_substeps);
        assert!(substeps >= MIN_SUBSTEPS_PER_TICK && substeps <= MAX_SUBSTEPS_PER_TICK);
        assert!(dt_us > 0);
        assert!(dt_us * u32::from(substeps) <= COSERAT_STEP_US);

        let stretch = clamp_stretch_ratio_bps(raw_stretch_bps);
        assert!(stretch >= MIN_STRETCH_RATIO_BPS && stretch <= MAX_ALLOWED_STRETCH_BPS);
    }
}
