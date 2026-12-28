#![forbid(unsafe_code)]
//! Audit QA tests for `ef-mtg-cards` catalog integrity, digest determinism,
//! singleton exemptions, and MTGJSON bounds validation.

use std::collections::BTreeMap;

use ef_mtg_cards::{
    CardAuditExpectation, CardBlueprint, CardType, CardTypeLine, CatalogAuditError,
    MAX_BOUNDED_MANA_VALUE, MAX_BOUNDED_STAT, MIN_BOUNDED_STAT, SingletonExemption, Supertype,
    WUBRG_MASK_MAX, are_stats_bounded_pure, audit_card_catalog, audit_evergreen_staples_catalog,
    audit_single_card, catalog_order_independent_digest, check_mana_value_consistency,
    is_valid_wubrg_mask_pure, parse_mana_cost, parse_mtgjson_set_json,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, ManaCost, ManaSymbol};

fn sample_blueprint(id: &str, name: &str, cost: ManaCost, ci: ColorIdentity) -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: cost,
        color_identity: ci,
        type_line: CardTypeLine::new(vec![], vec![CardType::Creature], vec!["Human".to_owned()]),
        power_toughness: Some((2, 2)),
        oracle_text: String::new(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

#[test]
fn staples_catalog_passes_audit_and_digest_is_order_independent() {
    let report = audit_evergreen_staples_catalog().expect("evergreen staples valid");
    assert!(report.card_count > 0);
    assert_eq!(report.order_independent_digest.len(), 16);

    let a = sample_blueprint(
        "card-a",
        "Alpha Scout",
        ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
        ]),
        ColorIdentity::from_color(Color::White),
    );
    let b = sample_blueprint(
        "card-b",
        "Beta Mage",
        ManaCost::new(vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Colored(Color::Blue),
        ]),
        ColorIdentity::from_color(Color::Blue),
    );

    let digest_ab = catalog_order_independent_digest(&[a.clone(), b.clone()]);
    let digest_ba = catalog_order_independent_digest(&[b, a]);
    assert_eq!(digest_ab, digest_ba);
    assert!(is_valid_wubrg_mask_pure(WUBRG_MASK_MAX));
    assert!(!is_valid_wubrg_mask_pure(WUBRG_MASK_MAX + 1));
    assert!(are_stats_bounded_pure(MIN_BOUNDED_STAT, MAX_BOUNDED_STAT));
    assert!(!are_stats_bounded_pure(MAX_BOUNDED_STAT + 1, 1));
}

#[test]
fn catalog_audit_and_mtgjson_parser_enforce_bounds_and_exemptions() {
    let bad_ci = sample_blueprint(
        "bad-ci",
        "Color Leak",
        ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]),
        ColorIdentity::from_color(Color::Blue),
    );
    assert!(matches!(
        audit_single_card(&bad_ci, CardAuditExpectation::default()),
        Err(CatalogAuditError::ManaCostIdentityMismatch { .. })
    ));

    let mut bad_stat = sample_blueprint(
        "bad-stat",
        "Overflow Titan",
        ManaCost::new(vec![ManaSymbol::Generic(4)]),
        ColorIdentity::EMPTY,
    );
    bad_stat.power_toughness = Some((MAX_BOUNDED_STAT + 10, 1));
    assert!(matches!(
        audit_single_card(&bad_stat, CardAuditExpectation::default()),
        Err(CatalogAuditError::StatOutOfBounds { .. })
    ));

    let huge_cost = ManaCost::new(vec![ManaSymbol::Generic(MAX_BOUNDED_MANA_VALUE + 1)]);
    assert!(check_mana_value_consistency(&huge_cost, None).is_err());

    let mut nonland_basic = sample_blueprint(
        "nonland-basic",
        "Weird Basic",
        ManaCost::default(),
        ColorIdentity::EMPTY,
    );
    nonland_basic.type_line.supertypes.push(Supertype::Basic);
    let err = audit_single_card(
        &nonland_basic,
        CardAuditExpectation {
            expected_mana_value: None,
            exemption_override: Some(SingletonExemption::BasicLand),
        },
    );
    assert!(matches!(
        err,
        Err(CatalogAuditError::InconsistentSingletonExemption { .. })
    ));

    let dup = sample_blueprint(
        "dup-id",
        "Copy One",
        ManaCost::default(),
        ColorIdentity::EMPTY,
    );
    assert!(matches!(
        audit_card_catalog(&[dup.clone(), dup], &BTreeMap::new()),
        Err(CatalogAuditError::DuplicateCardId { .. })
    ));

    // Singleton rule strictly caps non-exempt cards at 1 copy.
    assert!(SingletonExemption::SingletonOnly.is_copy_count_legal(1));
    assert!(!SingletonExemption::SingletonOnly.is_copy_count_legal(2));
    assert!(
        SingletonExemption::RepeatableRuleText {
            max_copies: Some(7)
        }
        .is_copy_count_legal(7)
    );
    assert!(
        !SingletonExemption::RepeatableRuleText {
            max_copies: Some(7)
        }
        .is_copy_count_legal(8)
    );

    // MTGJSON parser bounds mana symbol count and preserves diagnostics on '*/*' stats.
    let too_many_symbols = "{W}".repeat(65);
    assert!(parse_mana_cost("Too Many", &too_many_symbols).is_err());

    let json = r#"{
        "name": "Audit Set",
        "code": "AUD",
        "cards": [{
            "name": "Star Goyf",
            "manaCost": "{1}{G}",
            "colorIdentity": ["G"],
            "typeLine": "Creature -Lhurgoyf",
            "text": "Draw 2 cards. Custom clause here",
            "power": "*",
            "toughness": "1+*"
        }]
    }"#;
    let parsed = parse_mtgjson_set_json(json).expect("valid subset json");
    assert_eq!(parsed.blueprints.len(), 1);
    assert_eq!(parsed.blueprints[0].power_toughness, None);
    assert_eq!(parsed.blueprints[0].effects.len(), 1);
    assert!(
        parsed.diagnostics.len() >= 2,
        "expected non-numeric P/T and unknown clause diagnostics"
    );
}
