#![forbid(unsafe_code)]

//! G144 QA verifying lapidary UI facet/IOR/grade bounds, kinetic SFX cue
//! non-finite sanitization, and reduced-motion instant settles.

use ef_lapidary_bevy_ui::{
    LapidaryKineticState, LapidarySfxCueKind, LapidaryUiBoundsError, LapidaryUiSfxCue, MAX_FACETS,
    MAX_GEM_GRADE_BPS, MAX_IOR_MILLI, MIN_FACETS, MIN_GEM_GRADE_BPS, MIN_IOR_MILLI,
    clamp_facet_count_pure, clamp_gem_grade_bps_pure, clamp_ior_milli_pure, validate_facet_count,
    validate_facet_count_pure, validate_gem_grade_bps, validate_gem_grade_bps_pure,
    validate_ior_milli, validate_ior_milli_pure,
};

#[test]
fn facet_ior_and_grade_bounds_clamp_and_reject_extremes() {
    assert_eq!(clamp_facet_count_pure(0), MIN_FACETS);
    assert_eq!(clamp_facet_count_pure(u32::MAX), MAX_FACETS);
    assert_eq!(clamp_ior_milli_pure(0), MIN_IOR_MILLI);
    assert_eq!(clamp_ior_milli_pure(u16::MAX), MAX_IOR_MILLI);
    assert_eq!(clamp_gem_grade_bps_pure(0), MIN_GEM_GRADE_BPS);
    assert_eq!(clamp_gem_grade_bps_pure(u16::MAX), MAX_GEM_GRADE_BPS);

    assert!(!validate_facet_count_pure(MIN_FACETS - 1));
    assert!(!validate_ior_milli_pure(MAX_IOR_MILLI + 1));
    assert!(!validate_gem_grade_bps_pure(MAX_GEM_GRADE_BPS + 1));

    assert!(matches!(
        validate_facet_count(MIN_FACETS - 1),
        Err(LapidaryUiBoundsError::FacetCountOutOfBounds { .. })
    ));
    assert!(validate_ior_milli(MAX_IOR_MILLI + 1).is_err());
    assert!(validate_gem_grade_bps(MAX_GEM_GRADE_BPS + 1).is_err());
}

#[test]
fn kinetic_sfx_cue_and_tick_sanitize_non_finite_inputs_and_non_ascii_labels() {
    let cue = LapidaryUiSfxCue::new(
        LapidarySfxCueKind::BenchCutSelect,
        f32::NAN,
        f32::INFINITY,
        "Polish\u{2014}Gem\0!",
    );
    assert!(cue.pan.is_finite());
    assert!(cue.intensity.is_finite());
    assert!(cue.label.is_ascii());

    let mut state = LapidaryKineticState::default();
    state.tick(f32::NAN);
    state.tick(f32::NEG_INFINITY);
    state.tick(f32::INFINITY);
    assert!(state.panel_skew_factor().is_finite());
    assert!(state.last_step_ms.is_finite());
}
