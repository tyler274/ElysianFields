#![forbid(unsafe_code)]
//! G146 Lapidary Bevy UI preview bounds clamping and Ante modal state safety
//! E2E suite for `ef-lapidary-bevy-ui`.

use ef_lapidary_bevy_ui::{
    MAX_FACETS, MAX_GEM_GRADE_BPS, MAX_IOR_MILLI, MIN_FACETS, MIN_GEM_GRADE_BPS, MIN_IOR_MILLI,
    clamp_facet_count_pure, clamp_gem_grade_bps_pure, clamp_ior_milli_pure,
};

#[test]
fn g146_lapidary_ui_clamps_facets_ior_and_grade_bps() {
    assert_eq!(clamp_facet_count_pure(0), MIN_FACETS);
    assert_eq!(clamp_facet_count_pure(u32::MAX), MAX_FACETS);
    assert_eq!(clamp_ior_milli_pure(0), MIN_IOR_MILLI);
    assert_eq!(clamp_ior_milli_pure(u16::MAX), MAX_IOR_MILLI);
    assert_eq!(clamp_gem_grade_bps_pure(0), MIN_GEM_GRADE_BPS);
    assert_eq!(clamp_gem_grade_bps_pure(u16::MAX), MAX_GEM_GRADE_BPS);
}
