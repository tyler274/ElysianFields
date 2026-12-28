//! G143.9 QA regression tests for `ef-mtg-cards` covering:
//! - Evergreen staple registry integrity and order-independent catalog digests.
//! - WUBRG mask, stat, and mana-value consistency guards.
//! - Malformed MTGJSON payload rejection and hybrid/Phyrexian/X mana-cost parsing.

#![forbid(unsafe_code)]

use ef_mtg_cards::{
    CardImportError, MAX_BOUNDED_MANA_VALUE, MAX_BOUNDED_STAT, MIN_BOUNDED_STAT, WUBRG_MASK_MAX,
    are_stats_bounded_pure, audit_evergreen_staples_catalog, catalog_order_independent_digest,
    check_mana_value_consistency, evergreen_staples, is_valid_wubrg_mask_pure, parse_mana_cost,
    parse_mtgjson_set_json,
};

#[test]
fn evergreen_staples_audit_and_order_independent_digest() {
    let report = audit_evergreen_staples_catalog().expect("evergreen staples audit passes");
    assert!(report.card_count > 0);
    assert!(report.basic_land_count >= 5);
    assert_eq!(report.order_independent_digest.len(), 16);

    let registry = evergreen_staples();
    let staples: Vec<_> = registry.all().cloned().collect();
    assert_eq!(staples.len(), report.card_count);
    let mut reversed = staples.clone();
    reversed.reverse();
    let d1 = catalog_order_independent_digest(&staples);
    let d2 = catalog_order_independent_digest(&reversed);
    assert_eq!(d1, d2);
    assert_eq!(d1, report.order_independent_digest);

    for card in &staples {
        assert!(registry.get(&card.id).is_some());
    }
}

#[test]
fn wubrg_stat_and_mana_value_bounds_fail_closed() {
    assert!(is_valid_wubrg_mask_pure(0));
    assert!(is_valid_wubrg_mask_pure(WUBRG_MASK_MAX));
    assert!(!is_valid_wubrg_mask_pure(WUBRG_MASK_MAX + 1));
    assert!(!is_valid_wubrg_mask_pure(u8::MAX));

    assert!(are_stats_bounded_pure(MIN_BOUNDED_STAT, MAX_BOUNDED_STAT));
    assert!(!are_stats_bounded_pure(MIN_BOUNDED_STAT - 1, 0));
    assert!(!are_stats_bounded_pure(0, MAX_BOUNDED_STAT + 1));

    let bolt = parse_mana_cost("Bolt", "{R}").expect("parse {R}");
    assert!(check_mana_value_consistency(&bolt, Some(1)).is_ok());
    assert!(check_mana_value_consistency(&bolt, Some(2)).is_err());
    assert!(check_mana_value_consistency(&bolt, Some(MAX_BOUNDED_MANA_VALUE + 1)).is_err());

    // Malformed MTGJSON fails closed.
    assert!(parse_mtgjson_set_json("{not json").is_err());
    assert!(matches!(
        parse_mana_cost("Bad", "{Q}"),
        Err(CardImportError::InvalidManaCost { .. })
    ));
}

#[test]
fn hybrid_phyrexian_x_and_empty_mana_costs_parse_consistently() {
    let empty = parse_mana_cost("Land", "").expect("empty cost");
    assert_eq!(empty.mana_value(), 0);

    let complex = parse_mana_cost("Complex", "{X}{2}{W/U}{B/P}").expect("complex cost");
    assert_eq!(complex.mana_value(), 4);
    assert!(check_mana_value_consistency(&complex, Some(4)).is_ok());

    let err = parse_mana_cost("Unclosed", "{2}{U");
    assert!(matches!(err, Err(CardImportError::InvalidManaCost { .. })));
}
