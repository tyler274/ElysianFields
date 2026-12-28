#![forbid(unsafe_code)]
//! Integration tests for pure-integer GemCAD index-gear symmetry, Snell
//! critical-angle monotonicity, dispersion fire BPS, and intaglio relief bounds.

use bevy_gemcut_core::{
    GEMCAD_OPTICS_KANI_HARNESS_COUNT, GemcadOpticsBoundsError, GemcadOpticsInput, IntaglioMode,
    MAX_CRITICAL_ANGLE_MDEG, OPTICS_SCORE_MAX_BPS, dispersion_fire_bps_pure,
    evaluate_gemcad_intaglio_optics, expand_symmetry_steps, snell_critical_angle_mdeg_pure,
};

#[test]
fn index_gear_and_symmetry_expansion_accept_64_96_120_only() {
    assert_eq!(GEMCAD_OPTICS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        expand_symmetry_steps(96, 8, 96),
        Ok(vec![12, 24, 36, 48, 60, 72, 84, 96])
    );
    assert_eq!(expand_symmetry_steps(64, 4, 1), Ok(vec![1, 17, 33, 49]));
    assert_eq!(
        expand_symmetry_steps(120, 6, 1),
        Ok(vec![1, 21, 41, 61, 81, 101])
    );
    assert_eq!(
        expand_symmetry_steps(80, 8, 1),
        Err(GemcadOpticsBoundsError::UnsupportedIndexGear { gear: 80 })
    );
    assert_eq!(
        expand_symmetry_steps(96, 7, 1),
        Err(GemcadOpticsBoundsError::InvalidSymmetryFold { fold: 7, gear: 96 })
    );
}

#[test]
fn snell_critical_angle_dispersion_and_intaglio_relief_bounds_hold() {
    assert_eq!(
        snell_critical_angle_mdeg_pure(1_000),
        MAX_CRITICAL_ANGLE_MDEG
    );
    let glass = snell_critical_angle_mdeg_pure(1_500);
    let sapphire = snell_critical_angle_mdeg_pure(1_770);
    let diamond = snell_critical_angle_mdeg_pure(2_417);
    assert!(glass > sapphire && sapphire > diamond);
    assert!(dispersion_fire_bps_pure(2_417, 44) > dispersion_fire_bps_pure(1_500, 12));

    let front = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        index_gear: 96,
        symmetry_fold: 8,
        base_index: 96,
        ri_milli: 1_770,
        dispersion_milli: 18,
        host_thickness_um: 3_000,
        relief_depth_um: 1_200,
        mode: IntaglioMode::FrontTableIntaglio,
        iso_bps: 8_200,
        cos_bps: 7_800,
    })
    .expect("valid front intaglio");
    let essex = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        mode: IntaglioMode::EssexDomeReverseIntaglio,
        ..GemcadOpticsInput {
            index_gear: 96,
            symmetry_fold: 8,
            base_index: 96,
            ri_milli: 1_770,
            dispersion_milli: 18,
            host_thickness_um: 3_000,
            relief_depth_um: 1_200,
            mode: IntaglioMode::FrontTableIntaglio,
            iso_bps: 8_200,
            cos_bps: 7_800,
        }
    })
    .expect("valid essex dome reverse intaglio");
    assert_eq!(front.stride, 12);
    assert!(essex.optical_ascendancy_bps > front.optical_ascendancy_bps);
    assert!(essex.optical_ascendancy_bps <= OPTICS_SCORE_MAX_BPS);

    assert_eq!(
        evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
            index_gear: 96,
            symmetry_fold: 8,
            base_index: 1,
            ri_milli: 1_500,
            dispersion_milli: 10,
            host_thickness_um: 1_000,
            relief_depth_um: 900,
            mode: IntaglioMode::ReversePavilionIntaglio,
            iso_bps: 7_000,
            cos_bps: 7_000,
        }),
        Err(GemcadOpticsBoundsError::ReliefDepthOutOfRange {
            depth_um: 900,
            max_allowed_um: 800,
        })
    );
}
