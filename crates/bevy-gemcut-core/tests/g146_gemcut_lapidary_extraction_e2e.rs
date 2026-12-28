#![forbid(unsafe_code)]
//! G146 GemCAD `.asc` parsing, Snell/TIR critical-angle bounds, and intaglio
//! optics scoring E2E suite for `bevy-gemcut-core`.

use bevy_gemcut_core::{
    GemFormatError, IntaglioMode, MAX_DISPERSION_MILLI, MAX_RI_MILLI, MIN_RI_MILLI, PresetCut,
    intaglio_mode_bonus_bps, parse_asc, snell_critical_angle_mdeg_pure,
};

#[test]
fn g146_asc_parser_rejects_empty_and_oversize_inputs() {
    assert!(matches!(parse_asc(""), Err(GemFormatError::EmptyInput)));
    assert!(matches!(
        parse_asc("   \r\n\t  "),
        Err(GemFormatError::EmptyInput)
    ));
    let huge = "x".repeat(2 * 1024 * 1024);
    assert!(parse_asc(&huge).is_err());

    let preset = PresetCut::RoundBrilliant
        .to_design()
        .expect("round brilliant preset");
    let asc = bevy_gemcut_core::serialize_asc(&preset);
    let reparsed = parse_asc(&asc).expect("round-trip preset asc");
    assert_eq!(reparsed.tiers.len(), preset.tiers.len());
}

#[test]
fn g146_snell_critical_angle_and_intaglio_modes_stay_bounded() {
    let low = snell_critical_angle_mdeg_pure(MIN_RI_MILLI);
    let high = snell_critical_angle_mdeg_pure(MAX_RI_MILLI);
    assert!(low > high);
    assert!(high > 0 && low <= 90_000);
    assert_eq!(
        snell_critical_angle_mdeg_pure(0),
        snell_critical_angle_mdeg_pure(MIN_RI_MILLI)
    );
    const {
        assert!(MAX_DISPERSION_MILLI > 0);
    }

    assert_eq!(intaglio_mode_bonus_bps(IntaglioMode::FrontTableIntaglio), 0);
    assert_eq!(
        intaglio_mode_bonus_bps(IntaglioMode::ReversePavilionIntaglio),
        250
    );
    assert_eq!(
        intaglio_mode_bonus_bps(IntaglioMode::EssexDomeReverseIntaglio),
        500
    );
}
