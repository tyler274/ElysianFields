//! Append-only learned-design vault guards, fixed-point integer optical-cut
//! bounds, intaglio/reverse-intaglio relief depth validation, and monotone
//! material-quality to card power-bonus mapping.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero `HashMap`,
//! zero wall-clock/RNG access, and `wasm32-unknown-unknown`-clean.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum allowed refractive index in milli-RI (`1.000`).
pub const MIN_RI_MILLI: u16 = 1_000;
/// Maximum allowed refractive index in milli-RI (`3.500`).
pub const MAX_RI_MILLI: u16 = 3_500;

/// Minimum allowed crown/pavilion facet angle in millidegrees (`1.000` deg).
pub const MIN_FACET_ANGLE_MDEG: u32 = 1_000;
/// Maximum allowed crown/pavilion facet angle in millidegrees (`89.000` deg).
pub const MAX_FACET_ANGLE_MDEG: u32 = 89_000;

/// Minimum allowed facet tilt in millidegrees (`-45.000` deg).
pub const MIN_TILT_MDEG: i32 = -45_000;
/// Maximum allowed facet tilt in millidegrees (`+45.000` deg).
pub const MAX_TILT_MDEG: i32 = 45_000;

/// Minimum valid facet count for a bounded optical cut specification.
pub const MIN_FACET_COUNT: u16 = 4;
/// Maximum valid facet count for a bounded optical cut specification.
pub const MAX_FACET_COUNT: u16 = 512;

/// Minimum host stone thickness in micrometers (`0.500 mm`).
pub const MIN_HOST_THICKNESS_UM: u32 = 500;
/// Maximum host stone thickness in micrometers (`50.000 mm`).
pub const MAX_HOST_THICKNESS_UM: u32 = 50_000;
/// Minimum uncut structural wall left intact beneath a relief carving (`0.200 mm`).
pub const MIN_REMAINING_WALL_UM: u32 = 200;
/// Maximum relief heightfield dimension in pixels.
pub const MAX_RELIEF_DIM_PX: u16 = 1_024;

/// Maximum normalized optical score in basis points (`100.00%`).
pub const OPTICAL_SCORE_MAX_BPS: u16 = 10_000;

/// Design category persisted in a [`LearnedDesignVault`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignKind {
    /// Faceted GemCAD/ASC/GCS cutting diagram.
    GemCadCut,
    /// Front-table intaglio relief carving.
    IntaglioRelief,
    /// Reverse-intaglio pavilion carving.
    ReverseIntaglioRelief,
}

/// Ordered optical/craftsmanship quality tier for learned designs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityTier {
    Rough = 0,
    Standard = 1,
    Fine = 2,
    Masterwork = 3,
    Heirloom = 4,
}

impl QualityTier {
    /// Monotone base card power bonus contributed by this tier.
    #[must_use]
    pub const fn base_power_bonus(self) -> u16 {
        self as u16
    }

    /// Maps a numeric rank `0..=4` (clamped) to a [`QualityTier`].
    #[must_use]
    pub const fn from_rank(rank: u8) -> Self {
        match rank {
            0 => Self::Rough,
            1 => Self::Standard,
            2 => Self::Fine,
            3 => Self::Masterwork,
            _ => Self::Heirloom,
        }
    }
}

/// Carving surface targeted by an intaglio relief.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReliefCarvingFace {
    /// Carved into the top table surface.
    TableSurface,
    /// Reverse-carved from the pavilion underside.
    PavilionReverse,
}

/// Pure fixed-point integer optical-cut specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpticalCutSpec {
    /// Refractive index scaled by `1_000` (`1_000..=3_500`).
    pub refractive_index_milli: u16,
    /// Crown facet angle in millidegrees (`1_000..=89_000`).
    pub crown_angle_mdeg: u32,
    /// Pavilion facet angle in millidegrees (`1_000..=89_000`).
    pub pavilion_angle_mdeg: u32,
    /// Optical axis tilt in millidegrees (`-45_000..=45_000`).
    pub tilt_mdeg: i32,
    /// Total facet count (`4..=512`).
    pub facet_count: u16,
}

/// Pure integer errors for [`validate_optical_cut_spec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum OpticalCutBoundsError {
    #[error("refractive index {value} outside [{MIN_RI_MILLI}, {MAX_RI_MILLI}] milli-RI")]
    RefractiveIndexOutOfBounds { value: u16 },
    #[error("crown angle {value} outside [{MIN_FACET_ANGLE_MDEG}, {MAX_FACET_ANGLE_MDEG}] mdeg")]
    CrownAngleOutOfBounds { value: u32 },
    #[error("pavilion angle {value} outside [{MIN_FACET_ANGLE_MDEG}, {MAX_FACET_ANGLE_MDEG}] mdeg")]
    PavilionAngleOutOfBounds { value: u32 },
    #[error("tilt {value} outside [{MIN_TILT_MDEG}, {MAX_TILT_MDEG}] mdeg")]
    TiltOutOfBounds { value: i32 },
    #[error("facet count {value} outside [{MIN_FACET_COUNT}, {MAX_FACET_COUNT}]")]
    FacetCountOutOfBounds { value: u16 },
}

/// Validates fixed-point integer optical-cut bounds.
///
/// # Errors
///
/// Returns [`OpticalCutBoundsError`] when any field lies outside its safe physical range.
pub const fn validate_optical_cut_spec(
    spec: OpticalCutSpec,
) -> Result<OpticalCutSpec, OpticalCutBoundsError> {
    if spec.refractive_index_milli < MIN_RI_MILLI || spec.refractive_index_milli > MAX_RI_MILLI {
        return Err(OpticalCutBoundsError::RefractiveIndexOutOfBounds {
            value: spec.refractive_index_milli,
        });
    }
    if spec.crown_angle_mdeg < MIN_FACET_ANGLE_MDEG || spec.crown_angle_mdeg > MAX_FACET_ANGLE_MDEG
    {
        return Err(OpticalCutBoundsError::CrownAngleOutOfBounds {
            value: spec.crown_angle_mdeg,
        });
    }
    if spec.pavilion_angle_mdeg < MIN_FACET_ANGLE_MDEG
        || spec.pavilion_angle_mdeg > MAX_FACET_ANGLE_MDEG
    {
        return Err(OpticalCutBoundsError::PavilionAngleOutOfBounds {
            value: spec.pavilion_angle_mdeg,
        });
    }
    if spec.tilt_mdeg < MIN_TILT_MDEG || spec.tilt_mdeg > MAX_TILT_MDEG {
        return Err(OpticalCutBoundsError::TiltOutOfBounds {
            value: spec.tilt_mdeg,
        });
    }
    if spec.facet_count < MIN_FACET_COUNT || spec.facet_count > MAX_FACET_COUNT {
        return Err(OpticalCutBoundsError::FacetCountOutOfBounds {
            value: spec.facet_count,
        });
    }
    Ok(spec)
}

/// Pure integer intaglio / reverse-intaglio relief specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct IntaglioReliefSpec {
    /// Table or pavilion reverse carving surface.
    pub face: ReliefCarvingFace,
    /// Host pavilion/table thickness in micrometers (`500..=50_000`).
    pub host_thickness_um: u32,
    /// Signed requested carving depth in micrometers (must be `>= 0` and leave structural wall).
    pub relief_depth_um: i32,
    /// Heightfield grid width in pixels (`1..=1_024`).
    pub width_px: u16,
    /// Heightfield grid height in pixels (`1..=1_024`).
    pub height_px: u16,
}

/// Pure integer errors for [`validate_intaglio_relief_spec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum IntaglioReliefBoundsError {
    #[error(
        "host thickness {value} um outside [{MIN_HOST_THICKNESS_UM}, {MAX_HOST_THICKNESS_UM}] um"
    )]
    HostThicknessOutOfBounds { value: u32 },
    #[error("negative relief depth {value} um is invalid")]
    NegativeReliefDepth { value: i32 },
    #[error(
        "relief depth {depth_um} um exceeds safe carving limit {max_safe_um} um for host {host_thickness_um} um"
    )]
    ReliefDepthExceedsHost {
        depth_um: u32,
        host_thickness_um: u32,
        max_safe_um: u32,
    },
    #[error("relief grid dimensions {width_px}x{height_px} outside [1, {MAX_RELIEF_DIM_PX}]")]
    DimensionsOutOfBounds { width_px: u16, height_px: u16 },
}

/// Validates intaglio and reverse-intaglio relief depth inside host thickness.
///
/// Leaves at least [`MIN_REMAINING_WALL_UM`] uncut wall inside the host table
/// or pavilion.
///
/// # Errors
///
/// Returns [`IntaglioReliefBoundsError`] when thickness, depth, or dimensions are unsafe.
pub const fn validate_intaglio_relief_spec(
    spec: IntaglioReliefSpec,
) -> Result<IntaglioReliefSpec, IntaglioReliefBoundsError> {
    if spec.host_thickness_um < MIN_HOST_THICKNESS_UM
        || spec.host_thickness_um > MAX_HOST_THICKNESS_UM
    {
        return Err(IntaglioReliefBoundsError::HostThicknessOutOfBounds {
            value: spec.host_thickness_um,
        });
    }
    if spec.relief_depth_um < 0 {
        return Err(IntaglioReliefBoundsError::NegativeReliefDepth {
            value: spec.relief_depth_um,
        });
    }
    let depth_um = spec.relief_depth_um.cast_unsigned();
    let max_safe_um = spec.host_thickness_um.saturating_sub(MIN_REMAINING_WALL_UM);
    if depth_um > max_safe_um {
        return Err(IntaglioReliefBoundsError::ReliefDepthExceedsHost {
            depth_um,
            host_thickness_um: spec.host_thickness_um,
            max_safe_um,
        });
    }
    if spec.width_px == 0
        || spec.height_px == 0
        || spec.width_px > MAX_RELIEF_DIM_PX
        || spec.height_px > MAX_RELIEF_DIM_PX
    {
        return Err(IntaglioReliefBoundsError::DimensionsOutOfBounds {
            width_px: spec.width_px,
            height_px: spec.height_px,
        });
    }
    Ok(spec)
}

/// Computes the deterministic, monotone card power bonus for a material quality
/// tier and optical score in basis points (`0..=10_000`, clamped above `10_000`).
#[must_use]
pub const fn card_power_bonus_from_optical_score(tier: QualityTier, optical_score_bps: u16) -> u16 {
    let clamped_score = if optical_score_bps > OPTICAL_SCORE_MAX_BPS {
        OPTICAL_SCORE_MAX_BPS
    } else {
        optical_score_bps
    };
    let score_bonus = clamped_score / 2_500;
    tier.base_power_bonus().saturating_add(score_bonus)
}

/// Returns `true` when `(b_tier, b_score_bps)` produces a power bonus greater
/// than or equal to `(a_tier, a_score_bps)` whenever `a_tier <= b_tier` and
/// `a_score_bps <= b_score_bps`.
#[must_use]
pub const fn is_power_bonus_monotone_pair(
    a_tier: QualityTier,
    a_score_bps: u16,
    b_tier: QualityTier,
    b_score_bps: u16,
) -> bool {
    if (a_tier as u8) <= (b_tier as u8) && a_score_bps <= b_score_bps {
        let a_bonus = card_power_bonus_from_optical_score(a_tier, a_score_bps);
        let b_bonus = card_power_bonus_from_optical_score(b_tier, b_score_bps);
        b_bonus >= a_bonus
    } else {
        true
    }
}

/// Entry persisted inside an append-only [`LearnedDesignVault`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LearnedDesignEntry {
    /// Stable unique learned-design identifier.
    pub design_id: u64,
    /// Design format/category.
    pub kind: DesignKind,
    /// Optical/craftsmanship quality tier.
    pub tier: QualityTier,
    /// Optical score in basis points (`0..=10_000`).
    pub optical_score_bps: u16,
    /// Monotonic design revision number.
    pub version: u32,
    /// Truncated canonical content hash identifying the payload.
    pub payload_hash_prefix: u64,
    /// Optional validated optical cut bounds (required for `GemCadCut`).
    pub optical_cut: Option<OpticalCutSpec>,
    /// Optional validated relief bounds (required for intaglio kinds).
    pub relief: Option<IntaglioReliefSpec>,
}

/// Outcome of a successful [`LearnedDesignVault::learn`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultInsertOutcome {
    /// Newly appended learned design.
    Inserted,
    /// Exact duplicate already stored; vault unchanged.
    AlreadyPresent,
    /// Monotonic upgrade to a strictly higher [`QualityTier`] with non-regressing version/bonus.
    UpgradedTier,
}

/// Failure modes protecting append-only vault permanence and optical safety.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum VaultError {
    #[error("learned design {design_id} cannot be deleted from append-only vault")]
    DeletionForbidden { design_id: u64 },
    #[error(
        "learned design {design_id} rejects lower-tier overwrite ({incoming:?} < {existing:?})"
    )]
    OverwriteByLowerTier {
        design_id: u64,
        existing: QualityTier,
        incoming: QualityTier,
    },
    #[error(
        "learned design {design_id} rejects version regression ({incoming_version} < {existing_version})"
    )]
    VersionRegression {
        design_id: u64,
        existing_version: u32,
        incoming_version: u32,
    },
    #[error("learned design {design_id} rejects conflicting same-tier payload")]
    ConflictingSameTierPayload {
        design_id: u64,
        existing_hash: u64,
        incoming_hash: u64,
    },
    #[error(
        "learned design {design_id} rejects optical score regression ({incoming_score} < {existing_score})"
    )]
    OpticalScoreRegression {
        design_id: u64,
        existing_score: u16,
        incoming_score: u16,
    },
    #[error("missing optical cut specification for GemCAD design {design_id}")]
    MissingOpticalCutSpec { design_id: u64 },
    #[error("missing intaglio relief specification for relief design {design_id}")]
    MissingReliefSpec { design_id: u64 },
    #[error("optical score {value} exceeds {OPTICAL_SCORE_MAX_BPS} bps")]
    OpticalScoreOutOfBounds { value: u16 },
    #[error("optical cut bounds violation: {0}")]
    OpticalBounds(#[from] OpticalCutBoundsError),
    #[error("intaglio relief bounds violation: {0}")]
    IntaglioBounds(#[from] IntaglioReliefBoundsError),
}

/// Compact summary used by [`can_accept_vault_update`] to keep update guards
/// zero-allocation and proof-friendly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VaultEntrySummary {
    /// Optical/craftsmanship quality tier.
    pub tier: QualityTier,
    /// Truncated canonical content hash identifying the payload.
    pub payload_hash_prefix: u64,
    /// Monotonic design revision number.
    pub version: u32,
    /// Optical score in basis points (`0..=10_000`).
    pub optical_score_bps: u16,
}

/// Pure scalar decision rule governing whether an existing vault entry can be
/// updated by an incoming entry.
#[must_use]
pub const fn can_accept_vault_update(
    existing: VaultEntrySummary,
    incoming: VaultEntrySummary,
) -> bool {
    if (incoming.tier as u8) < (existing.tier as u8) {
        return false;
    }
    if incoming.version < existing.version {
        return false;
    }
    if incoming.optical_score_bps < existing.optical_score_bps {
        return false;
    }
    if (incoming.tier as u8) == (existing.tier as u8)
        && incoming.payload_hash_prefix != existing.payload_hash_prefix
    {
        return false;
    }
    true
}

/// Append-only vault protecting acquired GemCAD and Intaglio designs from
/// deletion, lower-tier overwrites, version regressions, and conflicting writes.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedDesignVault {
    entries: BTreeMap<u64, LearnedDesignEntry>,
}

impl LearnedDesignVault {
    /// Creates an empty append-only vault.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Returns the number of permanently retained designs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no designs have been learned yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns `true` when `design_id` is retained in the vault.
    #[must_use]
    pub fn contains(&self, design_id: u64) -> bool {
        self.entries.contains_key(&design_id)
    }

    /// Retrieves a learned design by ID.
    #[must_use]
    pub fn get(&self, design_id: u64) -> Option<&LearnedDesignEntry> {
        self.entries.get(&design_id)
    }

    /// Iterates retained entries in canonical sorted `design_id` order.
    pub fn entries(&self) -> impl Iterator<Item = &LearnedDesignEntry> {
        self.entries.values()
    }

    /// Attempts to validate and permanently record a learned design.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] on optical/intaglio bound violations, lower-tier
    /// overwrites, version regressions, score regressions, or conflicting same-tier
    /// payloads.
    pub fn learn(&mut self, entry: LearnedDesignEntry) -> Result<VaultInsertOutcome, VaultError> {
        if entry.optical_score_bps > OPTICAL_SCORE_MAX_BPS {
            return Err(VaultError::OpticalScoreOutOfBounds {
                value: entry.optical_score_bps,
            });
        }
        match entry.kind {
            DesignKind::GemCadCut => {
                let spec = entry.optical_cut.ok_or(VaultError::MissingOpticalCutSpec {
                    design_id: entry.design_id,
                })?;
                let _ = validate_optical_cut_spec(spec)?;
            }
            DesignKind::IntaglioRelief | DesignKind::ReverseIntaglioRelief => {
                let spec = entry.relief.ok_or(VaultError::MissingReliefSpec {
                    design_id: entry.design_id,
                })?;
                let _ = validate_intaglio_relief_spec(spec)?;
            }
        }

        if let Some(existing) = self.entries.get(&entry.design_id) {
            if entry.tier < existing.tier {
                return Err(VaultError::OverwriteByLowerTier {
                    design_id: entry.design_id,
                    existing: existing.tier,
                    incoming: entry.tier,
                });
            }
            if entry.version < existing.version {
                return Err(VaultError::VersionRegression {
                    design_id: entry.design_id,
                    existing_version: existing.version,
                    incoming_version: entry.version,
                });
            }
            if entry.optical_score_bps < existing.optical_score_bps {
                return Err(VaultError::OpticalScoreRegression {
                    design_id: entry.design_id,
                    existing_score: existing.optical_score_bps,
                    incoming_score: entry.optical_score_bps,
                });
            }
            if entry.tier == existing.tier
                && entry.payload_hash_prefix != existing.payload_hash_prefix
            {
                return Err(VaultError::ConflictingSameTierPayload {
                    design_id: entry.design_id,
                    existing_hash: existing.payload_hash_prefix,
                    incoming_hash: entry.payload_hash_prefix,
                });
            }
            if entry.tier == existing.tier
                && entry.version == existing.version
                && entry.optical_score_bps == existing.optical_score_bps
            {
                return Ok(VaultInsertOutcome::AlreadyPresent);
            }
            let _ = self.entries.insert(entry.design_id, entry);
            return Ok(VaultInsertOutcome::UpgradedTier);
        }

        let _ = self.entries.insert(entry.design_id, entry);
        Ok(VaultInsertOutcome::Inserted)
    }

    /// Always rejects deletion of any learned design to enforce append-only permanence.
    ///
    /// # Errors
    ///
    /// Always returns [`VaultError::DeletionForbidden`].
    pub const fn attempt_delete(&self, design_id: u64) -> Result<(), VaultError> {
        Err(VaultError::DeletionForbidden { design_id })
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_optical_and_intaglio_bounds_reject_invalid() {
        let ri_milli: u16 = kani::any();
        let crown_mdeg: u32 = kani::any();
        let pavilion_mdeg: u32 = kani::any();
        let tilt_mdeg: i32 = kani::any();
        let facet_count: u16 = kani::any();

        let cut = OpticalCutSpec {
            refractive_index_milli: ri_milli,
            crown_angle_mdeg: crown_mdeg,
            pavilion_angle_mdeg: pavilion_mdeg,
            tilt_mdeg,
            facet_count,
        };
        let cut_ok = (MIN_RI_MILLI..=MAX_RI_MILLI).contains(&ri_milli)
            && (MIN_FACET_ANGLE_MDEG..=MAX_FACET_ANGLE_MDEG).contains(&crown_mdeg)
            && (MIN_FACET_ANGLE_MDEG..=MAX_FACET_ANGLE_MDEG).contains(&pavilion_mdeg)
            && (MIN_TILT_MDEG..=MAX_TILT_MDEG).contains(&tilt_mdeg)
            && (MIN_FACET_COUNT..=MAX_FACET_COUNT).contains(&facet_count);
        assert_eq!(validate_optical_cut_spec(cut).is_ok(), cut_ok);

        let host_um: u32 = kani::any();
        let depth_um: i32 = kani::any();
        let width_px: u16 = kani::any();
        let height_px: u16 = kani::any();
        let relief = IntaglioReliefSpec {
            face: ReliefCarvingFace::PavilionReverse,
            host_thickness_um: host_um,
            relief_depth_um: depth_um,
            width_px,
            height_px,
        };
        let res = validate_intaglio_relief_spec(relief);
        if depth_um < 0 {
            assert!(res.is_err());
        } else if (MIN_HOST_THICKNESS_UM..=MAX_HOST_THICKNESS_UM).contains(&host_um) {
            let max_safe = host_um.saturating_sub(MIN_REMAINING_WALL_UM);
            if depth_um.cast_unsigned() > max_safe {
                assert!(res.is_err());
            }
        }
    }

    #[kani::proof]
    fn kani_vault_guard_and_power_bonus_monotone() {
        let t1_raw: u8 = kani::any();
        let t2_raw: u8 = kani::any();
        let s1: u16 = kani::any();
        let s2: u16 = kani::any();
        let t1 = QualityTier::from_rank(t1_raw);
        let t2 = QualityTier::from_rank(t2_raw);
        assert!(is_power_bonus_monotone_pair(t1, s1, t2, s2));

        let existing_hash: u64 = kani::any();
        let incoming_hash: u64 = kani::any();
        let existing_ver: u32 = kani::any();
        let incoming_ver: u32 = kani::any();

        let existing = VaultEntrySummary {
            tier: t1,
            payload_hash_prefix: existing_hash,
            version: existing_ver,
            optical_score_bps: s1,
        };
        let incoming = VaultEntrySummary {
            tier: t2,
            payload_hash_prefix: incoming_hash,
            version: incoming_ver,
            optical_score_bps: s2,
        };
        let accepted = can_accept_vault_update(existing, incoming);
        if (t2 as u8) < (t1 as u8) {
            assert!(!accepted);
        }
        if incoming_ver < existing_ver {
            assert!(!accepted);
        }
        if s2 < s1 {
            assert!(!accepted);
        }
        if (t2 as u8) == (t1 as u8) && incoming_hash != existing_hash {
            assert!(!accepted);
        }
    }
}
