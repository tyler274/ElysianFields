#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-mtg-cards`.

use ef_mtg_cards::{CardImportError, parse_mana_cost, parse_mtgjson_set_json};

#[test]
fn parse_mana_cost_rejects_plus_sign_and_oversized_inputs() {
    for bad in ["{+5}", "{+0}"] {
        let err = parse_mana_cost("Sign Spell", bad).expect_err("signed generic must fail");
        assert!(matches!(err, CardImportError::InvalidManaCost { .. }));
    }

    let huge_token = format!("{{{}}}", "1".repeat(64));
    let token_err = parse_mana_cost("Long Token", &huge_token).expect_err("long token must fail");
    assert!(matches!(token_err, CardImportError::InvalidManaCost { .. }));

    let too_many_symbols = "{1}".repeat(65);
    let sym_err =
        parse_mana_cost("Too Many", &too_many_symbols).expect_err("excess symbols must fail");
    assert!(matches!(sym_err, CardImportError::InvalidManaCost { .. }));
}

#[test]
fn oracle_clause_parser_rejects_plus_prefixed_quantities() {
    let raw = r#"{
        "name": "Audit Set",
        "code": "AUD",
        "cards": [
            {
                "name": "Signed Clause",
                "manaCost": "{1}{U}",
                "colorIdentity": ["U"],
                "typeLine": "Sorcery",
                "text": "Draw +2 cards. Gain +3 life. Deal deals +4 damage."
            }
        ]
    }"#;

    let report = parse_mtgjson_set_json(raw).expect("valid JSON set");
    assert_eq!(report.blueprints.len(), 1);
    assert!(report.blueprints[0].effects.is_empty());
    assert_eq!(report.diagnostics.len(), 3);
}

#[test]
fn valid_large_mana_cost_within_bounds_still_parses() {
    let sixty_four = "{1}".repeat(64);
    let cost = parse_mana_cost("Bounded", &sixty_four).expect("64 symbols allowed");
    assert_eq!(cost.mana_value(), 64);
}
