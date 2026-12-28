//! Pure-integer GemCAD `.asc` index-gear (`64`/`96`/`120`) and symmetry
//! bounds, Snell critical-angle and dispersion fire BPS bounds, and
//! standard vs. reverse-intaglio relief depth and optical ascendancy scoring
//! (`0..=10_000` bps).
//!
//! Zero floating-point math, zero `unsafe`, zero `HashMap`/`HashSet`, zero
//! wall-clock/RNG access, `wasm32`-clean, and strictly pure ASCII. Reuses
//! `crate::intaglio::IntaglioMode`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::intaglio::IntaglioMode;

/// Supported GemCAD `.asc` index-gear tooth counts.
pub const ALLOWED_INDEX_GEARS: [u16; 3] = [64, 96, 120];

/// Minimum physical refractive index in milli-RI (`1.000`).
pub const MIN_RI_MILLI: u16 = 1_000;

/// Maximum modeled refractive index in milli-RI (`3.500`).
pub const MAX_RI_MILLI: u16 = 3_500;

/// Maximum modeled Cauchy dispersion spread in milli-RI (`0.500`).
pub const MAX_DISPERSION_MILLI: u16 = 500;

/// Maximum Snell critical angle in millidegrees (`90.000 deg`).
pub const MAX_CRITICAL_ANGLE_MDEG: u32 = 90_000;

/// Maximum carved intaglio relief depth in micrometers (`2.500 mm`).
pub const MAX_RELIEF_DEPTH_UM: u32 = 2_500;

/// Minimum intact structural wall beneath carved relief (`0.200 mm`).
pub const MIN_STRUCTURAL_WALL_UM: u32 = 200;

/// Full normalized optical score ceiling in basis points (`100.00%`).
pub const OPTICS_SCORE_MAX_BPS: u16 = 10_000;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const GEMCAD_OPTICS_KANI_HARNESS_COUNT: usize = 2;

/// Pure-integer piecewise-linear anchor knots for `arcsin(1.000 / n)` in millidegrees.
const SNELL_KNOTS: [(u16, u32); 9] = [
    (1_000, 90_000),
    (1_150, 60_408),
    (1_333, 48_607),
    (1_500, 41_810),
    (1_770, 34_400),
    (2_000, 30_000),
    (2_417, 24_430),
    (3_000, 19_471),
    (3_500, 16_601),
];

/// Errors returned by GemCAD index-gear, optics, and intaglio relief checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum GemcadOpticsBoundsError {
    #[error("unsupported index gear {gear} (allowed: 64, 96, 120)")]
    UnsupportedIndexGear { gear: u16 },
    #[error("symmetry fold {fold} does not evenly divide index gear {gear}")]
    InvalidSymmetryFold { fold: u16, gear: u16 },
    #[error("index step {index} outside 1..={gear}")]
    IndexStepOutOfRange { index: u16, gear: u16 },
    #[error("refractive index {ri_milli} outside [{MIN_RI_MILLI}, {MAX_RI_MILLI}] milli-RI")]
    RefractiveIndexOutOfRange { ri_milli: u16 },
    #[error("dispersion {dispersion_milli} outside 0..={MAX_DISPERSION_MILLI} milli-RI")]
    DispersionOutOfRange { dispersion_milli: u16 },
    #[error(
        "host thickness {host_thickness_um} um below structural wall {MIN_STRUCTURAL_WALL_UM} um"
    )]
    HostThicknessTooThin { host_thickness_um: u32 },
    #[error("relief depth {depth_um} um exceeds allowed ceiling {max_allowed_um} um")]
    ReliefDepthOutOfRange { depth_um: u32, max_allowed_um: u32 },
    #[error("optical metric {field} ({bps} bps) outside 0..={OPTICS_SCORE_MAX_BPS}")]
    BpsOutOfRange { field: &'static str, bps: u16 },
}

/// Pure GemCAD index-gear validation shared with Kani proofs.
#[must_use]
pub const fn is_valid_index_gear_pure(gear: u16) -> bool {
    gear == 64 || gear == 96 || gear == 120
}

/// Pure symmetry-fold divisibility validation shared with Kani proofs.
#[must_use]
pub const fn is_valid_symmetry_fold_pure(gear: u16, fold: u16) -> bool {
    is_valid_index_gear_pure(gear) && fold > 0 && fold <= gear && gear.is_multiple_of(fold)
}

/// Validates a GemCAD `.asc` index gear, symmetry fold, and step index.
///
/// Returns the exact angular index stride (`gear / fold`).
///
/// # Errors
///
/// Returns [`GemcadOpticsBoundsError`] if the gear, fold, or index is invalid.
pub const fn validate_asc_index_and_symmetry(
    gear: u16,
    fold: u16,
    index_step: u16,
) -> Result<u16, GemcadOpticsBoundsError> {
    if !is_valid_index_gear_pure(gear) {
        return Err(GemcadOpticsBoundsError::UnsupportedIndexGear { gear });
    }
    if !is_valid_symmetry_fold_pure(gear, fold) {
        return Err(GemcadOpticsBoundsError::InvalidSymmetryFold { fold, gear });
    }
    if index_step == 0 || index_step > gear {
        return Err(GemcadOpticsBoundsError::IndexStepOutOfRange {
            index: index_step,
            gear,
        });
    }
    Ok(gear / fold)
}

/// Expands a base index across a valid symmetry fold in sorted `1..=gear` order.
///
/// # Errors
///
/// Returns [`GemcadOpticsBoundsError`] if the gear, fold, or base index is invalid.
pub fn expand_symmetry_steps(
    gear: u16,
    fold: u16,
    base_index: u16,
) -> Result<Vec<u16>, GemcadOpticsBoundsError> {
    let stride = validate_asc_index_and_symmetry(gear, fold, base_index)?;
    let mut steps = Vec::with_capacity(usize::from(fold));
    for k in 0..fold {
        let zero_based =
            (u32::from(base_index - 1) + u32::from(k) * u32::from(stride)) % u32::from(gear);
        steps.push(zero_based as u16 + 1);
    }
    steps.sort_unstable();
    Ok(steps)
}

/// Pure-integer Snell critical angle `arcsin(1/n)` in millidegrees (`0..=90_000`).
#[must_use]
pub const fn snell_critical_angle_mdeg_pure(ri_milli: u16) -> u32 {
    if ri_milli <= MIN_RI_MILLI {
        return MAX_CRITICAL_ANGLE_MDEG;
    }
    if ri_milli >= MAX_RI_MILLI {
        return SNELL_KNOTS[SNELL_KNOTS.len() - 1].1;
    }
    let mut i = 0;
    while i + 1 < SNELL_KNOTS.len() {
        let (r0, a0) = SNELL_KNOTS[i];
        let (r1, a1) = SNELL_KNOTS[i + 1];
        if ri_milli >= r0 && ri_milli <= r1 {
            let span_r = (r1 - r0) as u64;
            let pos = (ri_milli - r0) as u64;
            let drop = (a0 - a1) as u64 * pos / span_r;
            return a0 - (drop as u32);
        }
        i += 1;
    }
    SNELL_KNOTS[SNELL_KANI_FALLBACK_IDX].1
}

const SNELL_KANI_FALLBACK_IDX: usize = SNELL_KNOTS.len() - 1;

/// Pure-integer dispersion fire score bounded strictly within `0..=10_000` bps.
#[must_use]
pub const fn dispersion_fire_bps_pure(ri_milli: u16, dispersion_milli: u16) -> u16 {
    let ri_clamped = if ri_milli < MIN_RI_MILLI {
        MIN_RI_MILLI
    } else if ri_milli > MAX_RI_MILLI {
        MAX_RI_MILLI
    } else {
        ri_milli
    };
    let disp_clamped = if dispersion_milli > MAX_DISPERSION_MILLI {
        MAX_DISPERSION_MILLI
    } else {
        dispersion_milli
    };
    let ri_part = ((ri_clamped - MIN_RI_MILLI) as u32) * 1_600 / 2_500;
    let disp_part = (disp_clamped as u32) * 8_400 / (MAX_DISPERSION_MILLI as u32);
    let total = ri_part + disp_part;
    if total > (OPTICS_SCORE_MAX_BPS as u32) {
        OPTICS_SCORE_MAX_BPS
    } else {
        total as u16
    }
}

/// Pure optical ascendancy composite score bounded strictly within `0..=10_000` bps.
#[must_use]
pub const fn compute_optical_ascendancy_bps_pure(
    iso_bps: u16,
    cos_bps: u16,
    fire_bps: u16,
    relief_bps: u16,
    mode_bonus_bps: u16,
) -> u16 {
    let i = if iso_bps > OPTICS_SCORE_MAX_BPS {
        OPTICS_SCORE_MAX_BPS
    } else {
        iso_bps
    } as u32;
    let c = if cos_bps > OPTICS_SCORE_MAX_BPS {
        OPTICS_SCORE_MAX_BPS
    } else {
        cos_bps
    } as u32;
    let f = if fire_bps > OPTICS_SCORE_MAX_BPS {
        OPTICS_SCORE_MAX_BPS
    } else {
        fire_bps
    } as u32;
    let r = if relief_bps > OPTICS_SCORE_MAX_BPS {
        OPTICS_SCORE_MAX_BPS
    } else {
        relief_bps
    } as u32;
    let weighted = (i * 3_500 + c * 2_500 + f * 2_500 + r * 1_500) / (OPTICS_SCORE_MAX_BPS as u32);
    let total = weighted + (mode_bonus_bps as u32);
    if total > (OPTICS_SCORE_MAX_BPS as u32) {
        OPTICS_SCORE_MAX_BPS
    } else {
        total as u16
    }
}

/// Mode bonus awarded in optical ascendancy scoring for carved intaglio styles.
#[must_use]
pub const fn intaglio_mode_bonus_bps(mode: IntaglioMode) -> u16 {
    match mode {
        IntaglioMode::FrontTableIntaglio => 0,
        IntaglioMode::ReversePavilionIntaglio => 250,
        IntaglioMode::EssexDomeReverseIntaglio => 500,
    }
}

/// Input specification for pure-integer GemCAD + intaglio optics evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GemcadOpticsInput {
    pub index_gear: u16,
    pub symmetry_fold: u16,
    pub base_index: u16,
    pub ri_milli: u16,
    pub dispersion_milli: u16,
    pub host_thickness_um: u32,
    pub relief_depth_um: u32,
    pub mode: IntaglioMode,
    pub iso_bps: u16,
    pub cos_bps: u16,
}

/// Validated pure-integer optics and relief ascendancy report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GemcadOpticsReport {
    pub stride: u16,
    pub critical_angle_mdeg: u32,
    pub dispersion_fire_bps: u16,
    pub relief_score_bps: u16,
    pub optical_ascendancy_bps: u16,
    pub mode: IntaglioMode,
}

/// Evaluates GemCAD index gear, symmetry, Snell critical angle, dispersion
/// fire, intaglio relief bounds, and optical ascendancy score in pure integer math.
///
/// # Errors
///
/// Returns [`GemcadOpticsBoundsError`] on any invalid gear, symmetry, optics,
/// thickness, relief depth, or BPS input.
pub fn evaluate_gemcad_intaglio_optics(
    input: GemcadOpticsInput,
) -> Result<GemcadOpticsReport, GemcadOpticsBoundsError> {
    let stride =
        validate_asc_index_and_symmetry(input.index_gear, input.symmetry_fold, input.base_index)?;
    if input.ri_milli < MIN_RI_MILLI || input.ri_milli > MAX_RI_MILLI {
        return Err(GemcadOpticsBoundsError::RefractiveIndexOutOfRange {
            ri_milli: input.ri_milli,
        });
    }
    if input.dispersion_milli > MAX_DISPERSION_MILLI {
        return Err(GemcadOpticsBoundsError::DispersionOutOfRange {
            dispersion_milli: input.dispersion_milli,
        });
    }
    if input.host_thickness_um < MIN_STRUCTURAL_WALL_UM {
        return Err(GemcadOpticsBoundsError::HostThicknessTooThin {
            host_thickness_um: input.host_thickness_um,
        });
    }
    let wall_limit = input.host_thickness_um - MIN_STRUCTURAL_WALL_UM;
    let max_allowed_um = wall_limit.min(MAX_RELIEF_DEPTH_UM);
    if input.relief_depth_um > max_allowed_um {
        return Err(GemcadOpticsBoundsError::ReliefDepthOutOfRange {
            depth_um: input.relief_depth_um,
            max_allowed_um,
        });
    }
    if input.iso_bps > OPTICS_SCORE_MAX_BPS {
        return Err(GemcadOpticsBoundsError::BpsOutOfRange {
            field: "iso_bps",
            bps: input.iso_bps,
        });
    }
    if input.cos_bps > OPTICS_SCORE_MAX_BPS {
        return Err(GemcadOpticsBoundsError::BpsOutOfRange {
            field: "cos_bps",
            bps: input.cos_bps,
        });
    }

    let critical_angle_mdeg = snell_critical_angle_mdeg_pure(input.ri_milli);
    let dispersion_fire_bps = dispersion_fire_bps_pure(input.ri_milli, input.dispersion_milli);
    let relief_score_bps = ((u64::from(input.relief_depth_um) * u64::from(OPTICS_SCORE_MAX_BPS))
        / u64::from(MAX_RELIEF_DEPTH_UM)) as u16;
    let optical_ascendancy_bps = compute_optical_ascendancy_bps_pure(
        input.iso_bps,
        input.cos_bps,
        dispersion_fire_bps,
        relief_score_bps,
        intaglio_mode_bonus_bps(input.mode),
    );

    Ok(GemcadOpticsReport {
        stride,
        critical_angle_mdeg,
        dispersion_fire_bps,
        relief_score_bps,
        optical_ascendancy_bps,
        mode: input.mode,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// symmetry-fold validation accepts strictly gears `{64, 96, 120}` with
    /// exact positive divisors.
    #[kani::proof]
    fn proof_index_gear_and_symmetry_fold_exact() {
        let gear: u16 = kani::any();
        let fold: u16 = kani::any();
        let ok = is_valid_symmetry_fold_pure(gear, fold);
        let expected = (gear == 64 || gear == 96 || gear == 120)
            && fold > 0
            && fold <= gear
            && gear % fold == 0;
        assert!(ok == expected);
    }

    /// Unconditional proof (zero assumption escapes):
    /// Snell critical angle, dispersion fire BPS, and optical ascendancy score
    /// unconditionally remain inside their physical and BPS ceilings.
    #[kani::proof]
    fn proof_snell_dispersion_and_ascendancy_bounded() {
        let ri_milli: u16 = kani::any();
        let disp: u16 = kani::any();
        let iso: u16 = kani::any();
        let cos: u16 = kani::any();
        let relief: u16 = kani::any();
        let bonus: u16 = kani::any();

        let crit = snell_critical_angle_mdeg_pure(ri_milli);
        assert!(crit <= MAX_CRITICAL_ANGLE_MDEG);
        let fire = dispersion_fire_bps_pure(ri_milli, disp);
        assert!(fire <= OPTICS_SCORE_MAX_BPS);
        let score = compute_optical_ascendancy_bps_pure(iso, cos, fire, relief, bonus);
        assert!(score <= OPTICS_SCORE_MAX_BPS);
    }
}
