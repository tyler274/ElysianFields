#![forbid(unsafe_code)]

use ef_mtg_oracle::{
    CoverageMetrics, OracleTextBoundsError, parse_mana_cost_bounded, validate_oracle_text_bounds,
};

#[test]
fn g144_validate_oracle_text_rejects_extended_invisible_and_bidi_chars() {
    for bad in [
        "Fly\u{00AD}ing",
        "Fly\u{061C}ing",
        "Fly\u{180E}ing",
        "Fly\u{200B}ing",
        "Fly\u{200F}ing",
        "Fly\u{202E}ing",
        "Fly\u{2060}ing",
        "Fly\u{2065}ing",
        "Fly\u{2066}ing",
        "Fly\u{FEFF}ing",
        "Fly\0ing",
    ] {
        assert!(
            matches!(
                validate_oracle_text_bounds(bad),
                Err(OracleTextBoundsError::ForbiddenControlChar { .. })
            ),
            "expected rejection for {bad:?}"
        );
    }

    assert!(validate_oracle_text_bounds("Flying\nVigilance\t(reminder)").is_ok());
    assert!(validate_oracle_text_bounds("Draw {1}{U}").is_ok());
    assert!(validate_oracle_text_bounds("Unclosed {U").is_err());
    assert_eq!(CoverageMetrics::from_ir(&[]).coverage_pct, 100.0);
    assert!(parse_mana_cost_bounded("{100}").is_err());
    assert!(parse_mana_cost_bounded("{2}{U}{U}").is_ok());
}
