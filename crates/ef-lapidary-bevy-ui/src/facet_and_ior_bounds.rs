#![forbid(unsafe_code)]
//! Pure-integer facet-count, milli-IOR, and gem-grade basis-point bounds for
//! the headless-safe Lapidary Bench UI.
//!
//! Reuses canonical upstream bounds from `bevy-gemcut-core` and
//! `ef-lapidary-extraction` with zero floats, zero unordered maps, zero
//! wall-clock reads, and zero PRNG state.

use bevy_gemcut_core::{MAX_RI_MILLI, MIN_RI_MILLI, format::MAX_BINARY_TIERS};
use ef_lapidary_extraction::{AscendancyGrade, BPS_SCALE};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum allowed facet count exposed by the Lapidary Bench UI.
pub const MIN_FACETS: u32 = 1;

/// Maximum allowed facet count exposed by the Lapidary Bench UI,
/// aligned with `bevy_gemcut_core::format::MAX_BINARY_TIERS`.
pub const MAX_FACETS: u32 = MAX_BINARY_TIERS;

/// Default round-brilliant facet count used when initializing preview bounds.
pub const DEFAULT_FACETS: u32 = 58;

/// Minimum allowed refractive index in milli-IOR units (`1.000`, vacuum/air),
/// reused from `bevy_gemcut_core::MIN_RI_MILLI`.
pub const MIN_IOR_MILLI: u16 = MIN_RI_MILLI;

/// Maximum allowed refractive index in milli-IOR units (`3.000`) for UI controls.
pub const MAX_IOR_MILLI: u16 = 3_000;

/// Default quartz refractive index in milli-IOR units (`1.544`).
pub const DEFAULT_IOR_MILLI: u16 = 1_544;

/// Minimum allowed gem grade score in fixed-point basis points.
pub const MIN_GEM_GRADE_BPS: u16 = 0;

/// Maximum allowed gem grade score in fixed-point basis points (`10_000`),
/// reused from `ef_lapidary_extraction::BPS_SCALE`.
pub const MAX_GEM_GRADE_BPS: u16 = BPS_SCALE;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const LAPIDARY_BEVY_UI_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

const _: () = {
    assert!(MIN_FACETS >= 1);
    assert!(MAX_FACETS >= MIN_FACETS);
    assert!(DEFAULT_FACETS >= MIN_FACETS);
    assert!(DEFAULT_FACETS <= MAX_FACETS);
    assert!(MIN_IOR_MILLI == 1_000);
    assert!(MAX_IOR_MILLI == 3_000);
    assert!(MAX_IOR_MILLI <= MAX_RI_MILLI);
    assert!(DEFAULT_IOR_MILLI >= MIN_IOR_MILLI);
    assert!(DEFAULT_IOR_MILLI <= MAX_IOR_MILLI);
    assert!(MIN_GEM_GRADE_BPS == 0);
    assert!(MAX_GEM_GRADE_BPS == 10_000);
};

/// Fail-closed validation error returned when a Lapidary UI parameter exceeds
/// its canonical integer bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LapidaryUiBoundsError {
    /// Facet count is outside `MIN_FACETS..=MAX_FACETS`.
    #[error("facet count {facets} out of bounds ({min}..={max})")]
    FacetCountOutOfBounds {
        /// Requested facet count.
        facets: u32,
        /// Inclusive minimum allowed facet count.
        min: u32,
        /// Inclusive maximum allowed facet count.
        max: u32,
    },
    /// Refractive index milli-IOR is outside `MIN_IOR_MILLI..=MAX_IOR_MILLI`.
    #[error("milli-IOR {ior_milli} out of bounds ({min}..={max})")]
    IorMilliOutOfBounds {
        /// Requested refractive index in milli-IOR units.
        ior_milli: u16,
        /// Inclusive minimum allowed milli-IOR.
        min: u16,
        /// Inclusive maximum allowed milli-IOR.
        max: u16,
    },
    /// Gem grade score is outside `MIN_GEM_GRADE_BPS..=MAX_GEM_GRADE_BPS`.
    #[error("gem grade {grade_bps} bps out of bounds ({min}..={max})")]
    GemGradeBpsOutOfBounds {
        /// Requested grade score in basis points.
        grade_bps: u16,
        /// Inclusive minimum allowed basis points.
        min: u16,
        /// Inclusive maximum allowed basis points.
        max: u16,
    },
}

/// Clamps a raw facet count into `MIN_FACETS..=MAX_FACETS`.
#[must_use]
pub const fn clamp_facet_count_pure(raw: u32) -> u32 {
    if raw < MIN_FACETS {
        MIN_FACETS
    } else if raw > MAX_FACETS {
        MAX_FACETS
    } else {
        raw
    }
}

/// Returns `true` when `raw` lies inside `MIN_FACETS..=MAX_FACETS`.
#[must_use]
pub const fn validate_facet_count_pure(raw: u32) -> bool {
    raw >= MIN_FACETS && raw <= MAX_FACETS
}

/// Fail-closed check returning `raw` when inside `MIN_FACETS..=MAX_FACETS`.
pub const fn validate_facet_count(raw: u32) -> Result<u32, LapidaryUiBoundsError> {
    if validate_facet_count_pure(raw) {
        Ok(raw)
    } else {
        Err(LapidaryUiBoundsError::FacetCountOutOfBounds {
            facets: raw,
            min: MIN_FACETS,
            max: MAX_FACETS,
        })
    }
}

/// Clamps a raw refractive index in milli-IOR units into `MIN_IOR_MILLI..=MAX_IOR_MILLI`.
#[must_use]
pub const fn clamp_ior_milli_pure(raw: u16) -> u16 {
    if raw < MIN_IOR_MILLI {
        MIN_IOR_MILLI
    } else if raw > MAX_IOR_MILLI {
        MAX_IOR_MILLI
    } else {
        raw
    }
}

/// Returns `true` when `raw` lies inside `MIN_IOR_MILLI..=MAX_IOR_MILLI`.
#[must_use]
pub const fn validate_ior_milli_pure(raw: u16) -> bool {
    raw >= MIN_IOR_MILLI && raw <= MAX_IOR_MILLI
}

/// Fail-closed check returning `raw` when inside `MIN_IOR_MILLI..=MAX_IOR_MILLI`.
pub const fn validate_ior_milli(raw: u16) -> Result<u16, LapidaryUiBoundsError> {
    if validate_ior_milli_pure(raw) {
        Ok(raw)
    } else {
        Err(LapidaryUiBoundsError::IorMilliOutOfBounds {
            ior_milli: raw,
            min: MIN_IOR_MILLI,
            max: MAX_IOR_MILLI,
        })
    }
}

/// Clamps a raw gem grade score in basis points into `MIN_GEM_GRADE_BPS..=MAX_GEM_GRADE_BPS`.
#[must_use]
pub const fn clamp_gem_grade_bps_pure(raw: u16) -> u16 {
    if raw > MAX_GEM_GRADE_BPS {
        MAX_GEM_GRADE_BPS
    } else {
        raw
    }
}

/// Returns `true` when `raw` lies inside `MIN_GEM_GRADE_BPS..=MAX_GEM_GRADE_BPS`.
#[must_use]
pub const fn validate_gem_grade_bps_pure(raw: u16) -> bool {
    raw <= MAX_GEM_GRADE_BPS
}

/// Fail-closed check returning `raw` when inside `MIN_GEM_GRADE_BPS..=MAX_GEM_GRADE_BPS`.
pub const fn validate_gem_grade_bps(raw: u16) -> Result<u16, LapidaryUiBoundsError> {
    if validate_gem_grade_bps_pure(raw) {
        Ok(raw)
    } else {
        Err(LapidaryUiBoundsError::GemGradeBpsOutOfBounds {
            grade_bps: raw,
            min: MIN_GEM_GRADE_BPS,
            max: MAX_GEM_GRADE_BPS,
        })
    }
}

/// Clamps `raw_bps` into `0..=10_000` and maps it to its canonical [`AscendancyGrade`].
#[must_use]
pub const fn grade_from_raw_bps_pure(raw_bps: u16) -> AscendancyGrade {
    AscendancyGrade::from_score_bps(clamp_gem_grade_bps_pure(raw_bps))
}

/// Immutable, bounds-enforced Lapidary Bench UI preview parameter snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryUiPreviewBounds {
    facets: u32,
    ior_milli: u16,
    grade_bps: u16,
}

impl Default for LapidaryUiPreviewBounds {
    fn default() -> Self {
        Self {
            facets: DEFAULT_FACETS,
            ior_milli: DEFAULT_IOR_MILLI,
            grade_bps: MIN_GEM_GRADE_BPS,
        }
    }
}

impl LapidaryUiPreviewBounds {
    /// Constructs a snapshot by clamping all three parameters into their valid ranges.
    #[must_use]
    pub const fn new_clamped(facets: u32, ior_milli: u16, grade_bps: u16) -> Self {
        Self {
            facets: clamp_facet_count_pure(facets),
            ior_milli: clamp_ior_milli_pure(ior_milli),
            grade_bps: clamp_gem_grade_bps_pure(grade_bps),
        }
    }

    /// Constructs a snapshot only when every input passes strict fail-closed validation.
    pub const fn validate(
        facets: u32,
        ior_milli: u16,
        grade_bps: u16,
    ) -> Result<Self, LapidaryUiBoundsError> {
        let valid_facets = match validate_facet_count(facets) {
            Ok(v) => v,
            Err(err) => return Err(err),
        };
        let valid_ior = match validate_ior_milli(ior_milli) {
            Ok(v) => v,
            Err(err) => return Err(err),
        };
        let valid_grade = match validate_gem_grade_bps(grade_bps) {
            Ok(v) => v,
            Err(err) => return Err(err),
        };
        Ok(Self {
            facets: valid_facets,
            ior_milli: valid_ior,
            grade_bps: valid_grade,
        })
    }

    /// Bounded facet count (`MIN_FACETS..=MAX_FACETS`).
    #[must_use]
    pub const fn facets(&self) -> u32 {
        self.facets
    }

    /// Bounded refractive index in milli-IOR units (`MIN_IOR_MILLI..=MAX_IOR_MILLI`).
    #[must_use]
    pub const fn ior_milli(&self) -> u16 {
        self.ior_milli
    }

    /// Bounded gem grade score in basis points (`MIN_GEM_GRADE_BPS..=MAX_GEM_GRADE_BPS`).
    #[must_use]
    pub const fn grade_bps(&self) -> u16 {
        self.grade_bps
    }

    /// Returns `true` when all stored fields satisfy their canonical range invariants.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        validate_facet_count_pure(self.facets)
            && validate_ior_milli_pure(self.ior_milli)
            && validate_gem_grade_bps_pure(self.grade_bps)
    }

    /// Returns the canonical [`AscendancyGrade`] corresponding to `grade_bps`.
    #[must_use]
    pub const fn ascendancy_grade(&self) -> AscendancyGrade {
        AscendancyGrade::from_score_bps(self.grade_bps)
    }

    /// Applies a signed facet-count slider delta with widening saturation and clamping.
    #[must_use]
    pub const fn clamped_with_delta_facets(self, delta: i32) -> Self {
        let next = (self.facets as i64).saturating_add(delta as i64);
        let facets = if next <= MIN_FACETS as i64 {
            MIN_FACETS
        } else if next >= MAX_FACETS as i64 {
            MAX_FACETS
        } else {
            next as u32
        };
        Self { facets, ..self }
    }

    /// Applies a signed milli-IOR slider delta with widening saturation and clamping.
    #[must_use]
    pub const fn clamped_with_delta_ior(self, delta: i16) -> Self {
        let next = (self.ior_milli as i32).saturating_add(delta as i32);
        let ior_milli = if next <= MIN_IOR_MILLI as i32 {
            MIN_IOR_MILLI
        } else if next >= MAX_IOR_MILLI as i32 {
            MAX_IOR_MILLI
        } else {
            next as u16
        };
        Self { ior_milli, ..self }
    }

    /// Applies a signed gem-grade basis-point delta with widening saturation and clamping.
    #[must_use]
    pub const fn clamped_with_delta_grade_bps(self, delta: i16) -> Self {
        let next = (self.grade_bps as i32).saturating_add(delta as i32);
        let grade_bps = if next <= MIN_GEM_GRADE_BPS as i32 {
            MIN_GEM_GRADE_BPS
        } else if next >= MAX_GEM_GRADE_BPS as i32 {
            MAX_GEM_GRADE_BPS
        } else {
            next as u16
        };
        Self { grade_bps, ..self }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_facet_and_ior_clamping_and_validation_bounds() {
        let raw_facets: u32 = kani::any();
        let raw_ior: u16 = kani::any();
        let delta_facets: i32 = kani::any();
        let delta_ior: i16 = kani::any();

        let clamped_facets = clamp_facet_count_pure(raw_facets);
        assert!(clamped_facets >= MIN_FACETS && clamped_facets <= MAX_FACETS);
        assert_eq!(clamp_facet_count_pure(clamped_facets), clamped_facets);
        assert_eq!(
            validate_facet_count_pure(raw_facets),
            clamped_facets == raw_facets
        );
        assert_eq!(
            validate_facet_count(raw_facets).is_ok(),
            validate_facet_count_pure(raw_facets)
        );

        let clamped_ior = clamp_ior_milli_pure(raw_ior);
        assert!(clamped_ior >= MIN_IOR_MILLI && clamped_ior <= MAX_IOR_MILLI);
        assert_eq!(clamp_ior_milli_pure(clamped_ior), clamped_ior);
        assert_eq!(validate_ior_milli_pure(raw_ior), clamped_ior == raw_ior);
        assert_eq!(
            validate_ior_milli(raw_ior).is_ok(),
            validate_ior_milli_pure(raw_ior)
        );

        let base = LapidaryUiPreviewBounds::new_clamped(raw_facets, raw_ior, MIN_GEM_GRADE_BPS);
        let shifted = base
            .clamped_with_delta_facets(delta_facets)
            .clamped_with_delta_ior(delta_ior);
        assert!(shifted.facets() >= MIN_FACETS && shifted.facets() <= MAX_FACETS);
        assert!(shifted.ior_milli() >= MIN_IOR_MILLI && shifted.ior_milli() <= MAX_IOR_MILLI);
        assert!(shifted.is_valid());
    }

    #[kani::proof]
    fn kani_gem_grade_bps_and_preview_bounds_invariants() {
        let raw_facets: u32 = kani::any();
        let raw_ior: u16 = kani::any();
        let raw_bps: u16 = kani::any();
        let delta_bps: i16 = kani::any();

        let clamped_bps = clamp_gem_grade_bps_pure(raw_bps);
        assert!(clamped_bps <= MAX_GEM_GRADE_BPS);
        assert_eq!(clamp_gem_grade_bps_pure(clamped_bps), clamped_bps);
        assert_eq!(validate_gem_grade_bps_pure(raw_bps), clamped_bps == raw_bps);
        assert_eq!(
            validate_gem_grade_bps(raw_bps).is_ok(),
            validate_gem_grade_bps_pure(raw_bps)
        );
        assert_eq!(
            grade_from_raw_bps_pure(raw_bps),
            AscendancyGrade::from_score_bps(clamped_bps)
        );

        let preview = LapidaryUiPreviewBounds::new_clamped(raw_facets, raw_ior, raw_bps);
        assert!(preview.is_valid());
        let shifted = preview.clamped_with_delta_grade_bps(delta_bps);
        assert!(shifted.grade_bps() <= MAX_GEM_GRADE_BPS);
        assert!(shifted.is_valid());

        let validated = LapidaryUiPreviewBounds::validate(raw_facets, raw_ior, raw_bps);
        assert_eq!(
            validated.is_ok(),
            validate_facet_count_pure(raw_facets)
                && validate_ior_milli_pure(raw_ior)
                && validate_gem_grade_bps_pure(raw_bps)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_validates_facet_counts() {
        assert_eq!(clamp_facet_count_pure(0), MIN_FACETS);
        assert_eq!(clamp_facet_count_pure(1), 1);
        assert_eq!(clamp_facet_count_pure(58), 58);
        assert_eq!(clamp_facet_count_pure(MAX_FACETS), MAX_FACETS);
        assert_eq!(clamp_facet_count_pure(u32::MAX), MAX_FACETS);

        assert_eq!(validate_facet_count(58), Ok(58));
        assert_eq!(
            validate_facet_count(0),
            Err(LapidaryUiBoundsError::FacetCountOutOfBounds {
                facets: 0,
                min: MIN_FACETS,
                max: MAX_FACETS,
            })
        );
        assert_eq!(
            validate_facet_count(MAX_FACETS + 1),
            Err(LapidaryUiBoundsError::FacetCountOutOfBounds {
                facets: MAX_FACETS + 1,
                min: MIN_FACETS,
                max: MAX_FACETS,
            })
        );
    }

    #[test]
    fn clamps_and_validates_ior_milli_and_grade_bps() {
        assert_eq!(clamp_ior_milli_pure(0), MIN_IOR_MILLI);
        assert_eq!(clamp_ior_milli_pure(1_544), 1_544);
        assert_eq!(clamp_ior_milli_pure(2_417), 2_417);
        assert_eq!(clamp_ior_milli_pure(3_000), MAX_IOR_MILLI);
        assert_eq!(clamp_ior_milli_pure(u16::MAX), MAX_IOR_MILLI);

        assert_eq!(validate_ior_milli(2_417), Ok(2_417));
        assert_eq!(
            validate_ior_milli(999),
            Err(LapidaryUiBoundsError::IorMilliOutOfBounds {
                ior_milli: 999,
                min: MIN_IOR_MILLI,
                max: MAX_IOR_MILLI,
            })
        );
        assert_eq!(
            validate_ior_milli(3_001),
            Err(LapidaryUiBoundsError::IorMilliOutOfBounds {
                ior_milli: 3_001,
                min: MIN_IOR_MILLI,
                max: MAX_IOR_MILLI,
            })
        );

        assert_eq!(clamp_gem_grade_bps_pure(0), 0);
        assert_eq!(clamp_gem_grade_bps_pure(7_500), 7_500);
        assert_eq!(clamp_gem_grade_bps_pure(10_000), MAX_GEM_GRADE_BPS);
        assert_eq!(clamp_gem_grade_bps_pure(u16::MAX), MAX_GEM_GRADE_BPS);
        assert_eq!(
            validate_gem_grade_bps(10_001),
            Err(LapidaryUiBoundsError::GemGradeBpsOutOfBounds {
                grade_bps: 10_001,
                min: MIN_GEM_GRADE_BPS,
                max: MAX_GEM_GRADE_BPS,
            })
        );
        assert_eq!(
            grade_from_raw_bps_pure(u16::MAX),
            AscendancyGrade::from_score_bps(MAX_GEM_GRADE_BPS)
        );
    }

    #[test]
    fn preview_bounds_deltas_saturate_and_never_escape() {
        let base = LapidaryUiPreviewBounds::default();
        assert!(base.is_valid());
        assert_eq!(base.facets(), DEFAULT_FACETS);
        assert_eq!(base.ior_milli(), DEFAULT_IOR_MILLI);
        assert_eq!(base.grade_bps(), 0);

        let low = base
            .clamped_with_delta_facets(i32::MIN)
            .clamped_with_delta_ior(i16::MIN)
            .clamped_with_delta_grade_bps(i16::MIN);
        assert_eq!(low.facets(), MIN_FACETS);
        assert_eq!(low.ior_milli(), MIN_IOR_MILLI);
        assert_eq!(low.grade_bps(), MIN_GEM_GRADE_BPS);
        assert!(low.is_valid());

        let high = base
            .clamped_with_delta_facets(i32::MAX)
            .clamped_with_delta_ior(i16::MAX)
            .clamped_with_delta_grade_bps(i16::MAX);
        assert_eq!(high.facets(), MAX_FACETS);
        assert_eq!(high.ior_milli(), MAX_IOR_MILLI);
        assert_eq!(high.grade_bps(), MAX_GEM_GRADE_BPS);
        assert!(high.is_valid());
    }
}
