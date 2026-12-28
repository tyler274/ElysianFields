//! E2E audit tests for `bevy-gemcut-core`: GemCAD `.asc` parsing bounds,
//! optical brilliance/fire invariants, and Intaglio vs. reverse-Intaglio relief.

#![forbid(unsafe_code)]

use bevy_gemcut_core::{
    GemcadOpticsBoundsError, GemcadOpticsInput, IntaglioMode, MAX_RELIEF_DEPTH_UM,
    MIN_STRUCTURAL_WALL_UM, OPTICS_SCORE_MAX_BPS, evaluate_gemcad_intaglio_optics,
    expand_symmetry_steps, parse_asc, validate_asc_index_and_symmetry,
};

#[test]
fn gemcad_asc_parser_rejects_nan_malformed_tiers_and_out_of_range_angles() {
    let nan_asc = "GemCad 4.5\ng 96 1.54\ny 4 1\na NaN 1.0 1\n";
    assert!(parse_asc(nan_asc).is_err());

    let inf_asc = "GemCad 4.5\ng 96 1.54\ny 4 1\na inf 1.0 1\n";
    assert!(parse_asc(inf_asc).is_err());

    let bad_angle = "GemCad 4.5\ng 96 1.54\ny 4 1\na 95.0 1.0 1\n";
    assert!(parse_asc(bad_angle).is_err());

    let malformed_tier = "GemCad 4.5\ng 96 1.54\ny 4 1\na 41.0\n";
    assert!(parse_asc(malformed_tier).is_err());

    let out_of_range_idx = "GemCad 4.5\ng 96 1.54\ny 4 1\na 41.0 1.0 999\n";
    assert!(parse_asc(out_of_range_idx).is_err());

    // Valid minimal .asc round-trips cleanly.
    let valid_asc = "GemCad 4.5\ng 96 1.54\ny 4 1\na 41.0 1.0 12 36\n";
    let parsed = parse_asc(valid_asc).expect("valid asc");
    assert_eq!(parsed.gear, 96);
    assert_eq!(parsed.tiers.len(), 1);
}

#[test]
fn gemcad_index_symmetry_and_intaglio_vs_reverse_intaglio_bounds() {
    assert_eq!(
        validate_asc_index_and_symmetry(96, 8, 0),
        Err(GemcadOpticsBoundsError::IndexStepOutOfRange { index: 0, gear: 96 })
    );
    assert_eq!(
        validate_asc_index_and_symmetry(96, 7, 1),
        Err(GemcadOpticsBoundsError::InvalidSymmetryFold { fold: 7, gear: 96 })
    );
    assert_eq!(
        validate_asc_index_and_symmetry(100, 4, 1),
        Err(GemcadOpticsBoundsError::UnsupportedIndexGear { gear: 100 })
    );

    let steps = expand_symmetry_steps(96, 4, 12).expect("4-fold symmetry");
    assert_eq!(steps, vec![12, 36, 60, 84]);

    let standard = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        index_gear: 96,
        symmetry_fold: 8,
        base_index: 12,
        ri_milli: 2_417,
        dispersion_milli: 44,
        host_thickness_um: 3_000,
        relief_depth_um: 1_200,
        mode: IntaglioMode::FrontTableIntaglio,
        iso_bps: 8_800,
        cos_bps: 8_200,
    })
    .expect("standard intaglio");
    assert!(standard.optical_ascendancy_bps <= OPTICS_SCORE_MAX_BPS);

    let reverse = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        index_gear: 96,
        symmetry_fold: 8,
        base_index: 12,
        ri_milli: 2_417,
        dispersion_milli: 44,
        host_thickness_um: 3_000,
        relief_depth_um: 1_200,
        mode: IntaglioMode::ReversePavilionIntaglio,
        iso_bps: 8_800,
        cos_bps: 8_200,
    })
    .expect("reverse intaglio");
    assert!(reverse.optical_ascendancy_bps <= OPTICS_SCORE_MAX_BPS);
    assert!(reverse.optical_ascendancy_bps >= standard.optical_ascendancy_bps);

    // Thin host breaching structural wall MUST fail closed.
    let thin = evaluate_gemcad_intaglio_optics(GemcadOpticsInput {
        index_gear: 96,
        symmetry_fold: 8,
        base_index: 12,
        ri_milli: 1_540,
        dispersion_milli: 15,
        host_thickness_um: MIN_STRUCTURAL_WALL_UM + 100,
        relief_depth_um: MAX_RELIEF_DEPTH_UM,
        mode: IntaglioMode::EssexDomeReverseIntaglio,
        iso_bps: 7_000,
        cos_bps: 7_000,
    });
    assert!(thin.is_err());
}
