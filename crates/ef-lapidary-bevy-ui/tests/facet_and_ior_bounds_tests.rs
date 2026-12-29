//! Integration tests for `ef_lapidary_bevy_ui::facet_and_ior_bounds`.

use ef_lapidary_bevy_ui::{
    DEFAULT_FACETS, DEFAULT_IOR_MILLI, LAPIDARY_BEVY_UI_BOUNDS_KANI_HARNESS_COUNT,
    LapidaryUiBoundsError, LapidaryUiPreviewBounds, MAX_FACETS, MAX_GEM_GRADE_BPS, MAX_IOR_MILLI,
    MIN_FACETS, MIN_GEM_GRADE_BPS, MIN_IOR_MILLI, clamp_facet_count_pure, clamp_gem_grade_bps_pure,
    clamp_ior_milli_pure, grade_from_raw_bps_pure, validate_facet_count, validate_gem_grade_bps,
    validate_ior_milli,
};
use ef_lapidary_extraction::AscendancyGrade;

#[test]
fn exported_constants_and_clamping_match_domain_ranges() {
    assert_eq!(LAPIDARY_BEVY_UI_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_FACETS, 1);
    assert_eq!(MAX_FACETS, bevy_gemcut_core::format::MAX_BINARY_TIERS);
    assert_eq!(DEFAULT_FACETS, 58);
    assert_eq!(MIN_IOR_MILLI, 1_000);
    assert_eq!(MAX_IOR_MILLI, 3_000);
    assert_eq!(DEFAULT_IOR_MILLI, 1_544);
    assert_eq!(MIN_GEM_GRADE_BPS, 0);
    assert_eq!(MAX_GEM_GRADE_BPS, 10_000);

    assert_eq!(clamp_facet_count_pure(0), MIN_FACETS);
    assert_eq!(clamp_facet_count_pure(9_999), MAX_FACETS);
    assert_eq!(clamp_ior_milli_pure(500), MIN_IOR_MILLI);
    assert_eq!(clamp_ior_milli_pure(4_500), MAX_IOR_MILLI);
    assert_eq!(clamp_gem_grade_bps_pure(55_000), MAX_GEM_GRADE_BPS);

    assert_eq!(
        validate_facet_count(0),
        Err(LapidaryUiBoundsError::FacetCountOutOfBounds {
            facets: 0,
            min: MIN_FACETS,
            max: MAX_FACETS,
        })
    );
    assert_eq!(
        validate_ior_milli(3_500),
        Err(LapidaryUiBoundsError::IorMilliOutOfBounds {
            ior_milli: 3_500,
            min: MIN_IOR_MILLI,
            max: MAX_IOR_MILLI,
        })
    );
    assert_eq!(
        validate_gem_grade_bps(10_500),
        Err(LapidaryUiBoundsError::GemGradeBpsOutOfBounds {
            grade_bps: 10_500,
            min: MIN_GEM_GRADE_BPS,
            max: MAX_GEM_GRADE_BPS,
        })
    );
}

#[test]
fn preview_bounds_validate_roundtrip_and_align_with_ascendancy_grade() {
    let preview = LapidaryUiPreviewBounds::validate(72, 2_417, 9_250)
        .expect("diamond-like valid parameters must pass");
    assert!(preview.is_valid());
    assert_eq!(preview.facets(), 72);
    assert_eq!(preview.ior_milli(), 2_417);
    assert_eq!(preview.grade_bps(), 9_250);
    assert_eq!(
        preview.ascendancy_grade(),
        AscendancyGrade::from_score_bps(9_250)
    );
    assert_eq!(
        grade_from_raw_bps_pure(12_000),
        AscendancyGrade::from_score_bps(MAX_GEM_GRADE_BPS)
    );

    let clamped = LapidaryUiPreviewBounds::new_clamped(0, 9_000, 60_000);
    assert_eq!(clamped.facets(), MIN_FACETS);
    assert_eq!(clamped.ior_milli(), MAX_IOR_MILLI);
    assert_eq!(clamped.grade_bps(), MAX_GEM_GRADE_BPS);
    assert!(clamped.is_valid());
    assert!(LapidaryUiPreviewBounds::validate(0, 2_000, 5_000).is_err());
    assert!(LapidaryUiPreviewBounds::validate(58, 999, 5_000).is_err());
    assert!(LapidaryUiPreviewBounds::validate(58, 2_000, 10_001).is_err());
}
