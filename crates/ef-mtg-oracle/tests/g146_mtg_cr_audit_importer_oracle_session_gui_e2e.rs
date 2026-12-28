//! G146.66 E2E tests for `ef-mtg-oracle`.
//!
//! Covers oracle text bounds rejecting control/invisible/bidi characters,
//! mana cost bounds, and empty-IR coverage safety.

#![forbid(unsafe_code)]

use ef_mtg_oracle::{
    CoverageMetrics, OracleTextBoundsError, parse_mana_cost_bounded, validate_oracle_text_bounds,
};

#[test]
fn oracle_bounds_reject_control_invisible_bidi_and_oversize_mana() {
    for hostile in [
        "Draw\0 a card",
        "Draw\x1b a card",
        "Draw\u{200B} a card",
        "Draw\u{202E} a card",
        "Draw\u{FEFF} a card",
        "Draw\u{00AD} a card",
    ] {
        assert!(
            matches!(
                validate_oracle_text_bounds(hostile),
                Err(OracleTextBoundsError::ForbiddenControlChar { .. })
            ),
            "expected rejection for {hostile:?}"
        );
    }

    assert!(validate_oracle_text_bounds("Flying\nVigilance").is_ok());
    assert!(parse_mana_cost_bounded("{100}").is_err());
    assert!(parse_mana_cost_bounded("{1}{W}{U}").is_ok());
    assert_eq!(CoverageMetrics::from_ir(&[]).coverage_pct, 100.0);
}
