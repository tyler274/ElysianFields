#![forbid(unsafe_code)]

//! G143 QA verifying evergreen card catalog pure-ASCII formatting, deterministic
//! order-independent digests, and MTGJSON import validation error diagnostics.

use ef_mtg_cards::{
    MAX_BOUNDED_MANA_VALUE, audit_evergreen_staples_catalog, catalog_order_independent_digest,
    evergreen_staples, parse_mana_cost, parse_mtgjson_set_json,
};

#[test]
fn evergreen_catalog_names_ids_and_oracle_fields_are_pure_ascii() {
    let registry = evergreen_staples();
    let cards: Vec<_> = registry.all().cloned().collect();
    assert!(!cards.is_empty());

    for card in &cards {
        assert!(card.name.is_ascii(), "non-ASCII name: {:?}", card.name);
        assert!(card.id.0.is_ascii(), "non-ASCII id: {:?}", card.id.0);
        assert!(
            card.oracle_text.is_ascii(),
            "non-ASCII oracle text for {}",
            card.name
        );
        assert!(
            card.mana_cost.mana_value() <= MAX_BOUNDED_MANA_VALUE,
            "mana value out of bounds for {}",
            card.name
        );
    }

    let report = audit_evergreen_staples_catalog().expect("audit must pass");
    assert_eq!(
        report.order_independent_digest,
        catalog_order_independent_digest(&cards)
    );
}

#[test]
fn mtgjson_set_import_and_mana_cost_errors_stay_ascii_and_fail_closed() {
    let err = parse_mtgjson_set_json("{\"data\": {\"cards\": \"not_an_array\"}}")
        .expect_err("malformed cards field must fail closed");
    assert!(err.to_string().is_ascii());

    for bad_cost in ["{Q}", "{2/Z}", "{W", "W}"] {
        let cost_err =
            parse_mana_cost("InvalidCard", bad_cost).expect_err("invalid mana cost must fail");
        assert!(
            cost_err.to_string().is_ascii(),
            "non-ASCII error for {bad_cost:?}"
        );
    }
}
