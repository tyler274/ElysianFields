#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-mtg-cards`.
//!
//! Covers catalog integrity exact boundaries, exhaustive WUBRG mask validation,
//! singleton exemption rules, hybrid/Phyrexian/colorless/X mana-cost parsing,
//! oracle metadata and commander-eligibility rules, color-identity registry
//! filtering, and order-independent digest parity/sensitivity.

use std::collections::BTreeMap;

use ef_mtg_cards::{
    CARDS_AUDIT_KANI_HARNESS_COUNT, CardAuditExpectation, CardBlueprint, CardImportError,
    CardRegistry, CardType, CardTypeLine, CatalogAuditError, CatalogAuditReport, EffectNode,
    MAX_BOUNDED_MANA_VALUE, MAX_BOUNDED_STAT, MIN_BOUNDED_STAT, SingletonExemption, Supertype,
    TargetFilter, WUBRG_MASK_MAX, are_stats_bounded_pure, audit_card_catalog,
    audit_evergreen_staples_catalog, audit_single_card, catalog_order_independent_digest,
    check_mana_value_consistency, evergreen_staples, is_valid_wubrg_mask_pure, parse_mana_cost,
    parse_mtgjson_set_json,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, ManaCost, ManaSymbol};

fn base_creature(id: &str, name: &str) -> CardBlueprint {
    CardBlueprint {
        id: CardDefId::new(id),
        name: name.to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::White),
        ]),
        color_identity: ColorIdentity::from_color(Color::White),
        type_line: CardTypeLine::new(vec![], vec![CardType::Creature], vec!["Soldier".to_owned()]),
        power_toughness: Some((2, 2)),
        oracle_text: String::new(),
        keywords: Vec::new(),
        effects: Vec::new(),
        activated: Vec::new(),
        triggered: Vec::new(),
    }
}

#[test]
fn catalog_integrity_wubrg_mask_stats_mv_and_singleton_exemptions() {
    assert_eq!(CARDS_AUDIT_KANI_HARNESS_COUNT, 2);

    // Exhaustive 8-bit WUBRG mask check.
    for mask in 0_u8..=u8::MAX {
        assert_eq!(is_valid_wubrg_mask_pure(mask), mask <= WUBRG_MASK_MAX);
    }

    // Evergreen staples exact counts and JSON round-trip.
    let report = audit_evergreen_staples_catalog().expect("staples pass audit");
    assert_eq!(report.card_count, 16);
    assert_eq!(report.basic_land_count, 5);
    assert_eq!(report.repeatable_count, 0);
    assert_eq!(report.order_independent_digest.len(), 16);
    let r_json = serde_json::to_string(&report).expect("encode report");
    let r_back: CatalogAuditReport = serde_json::from_str(&r_json).expect("decode report");
    assert_eq!(r_back, report);

    // Empty/whitespace id and name rejections.
    let blank_id = base_creature("   ", "No Id");
    assert!(matches!(
        audit_single_card(&blank_id, CardAuditExpectation::default()),
        Err(CatalogAuditError::EmptyCardId { .. })
    ));
    let blank_name = base_creature("valid-id", "   ");
    assert!(matches!(
        audit_single_card(&blank_name, CardAuditExpectation::default()),
        Err(CatalogAuditError::EmptyCardName { .. })
    ));

    // Mana value exact ceiling and +1 rejection.
    let at_mv_cap = ManaCost::new(vec![ManaSymbol::Generic(MAX_BOUNDED_MANA_VALUE)]);
    assert_eq!(
        check_mana_value_consistency(&at_mv_cap, Some(MAX_BOUNDED_MANA_VALUE)),
        Ok(MAX_BOUNDED_MANA_VALUE)
    );
    let over_mv_cap = ManaCost::new(vec![ManaSymbol::Generic(MAX_BOUNDED_MANA_VALUE + 1)]);
    assert_eq!(
        check_mana_value_consistency(&over_mv_cap, None),
        Err(MAX_BOUNDED_MANA_VALUE + 1)
    );

    // Stat bounds exact edges and out-of-range checks.
    assert!(are_stats_bounded_pure(MIN_BOUNDED_STAT, MAX_BOUNDED_STAT));
    assert!(!are_stats_bounded_pure(MIN_BOUNDED_STAT - 1, 0));
    assert!(!are_stats_bounded_pure(0, MAX_BOUNDED_STAT + 1));

    // Singleton exemptions: BasicLand, RepeatableRuleText (capped/unlimited), SingletonOnly.
    let mut basic_land = base_creature("basic-plains", "Basic Plains");
    basic_land.type_line = CardTypeLine::new(
        vec![Supertype::Basic],
        vec![CardType::Land],
        vec!["Plains".to_owned()],
    );
    basic_land.mana_cost = ManaCost::default();
    assert_eq!(
        SingletonExemption::classify(&basic_land, None),
        SingletonExemption::BasicLand
    );
    assert!(SingletonExemption::BasicLand.is_copy_count_legal(99));

    let capped = SingletonExemption::RepeatableRuleText {
        max_copies: Some(7),
    };
    assert!(capped.allows_multiple_copies());
    assert!(capped.is_copy_count_legal(0));
    assert!(capped.is_copy_count_legal(7));
    assert!(!capped.is_copy_count_legal(8));

    let unlimited = SingletonExemption::RepeatableRuleText { max_copies: None };
    assert!(unlimited.is_copy_count_legal(u8::MAX));

    assert!(!SingletonExemption::SingletonOnly.allows_multiple_copies());
    assert!(SingletonExemption::SingletonOnly.is_copy_count_legal(0));
    assert!(SingletonExemption::SingletonOnly.is_copy_count_legal(1));
    assert!(!SingletonExemption::SingletonOnly.is_copy_count_legal(2));

    // Non-basic creature (and Basic non-land creature) cannot carry BasicLand exemption.
    let mut basic_creature = base_creature("basic-nonland", "Basic Creature");
    basic_creature.type_line.supertypes.push(Supertype::Basic);
    assert!(matches!(
        audit_single_card(
            &basic_creature,
            CardAuditExpectation {
                expected_mana_value: None,
                exemption_override: Some(SingletonExemption::BasicLand),
            }
        ),
        Err(CatalogAuditError::InconsistentSingletonExemption { .. })
    ));

    // Repeatable expectation increments repeatable_count inside catalog report.
    let mut exps = BTreeMap::new();
    exps.insert(
        "rep-card".to_owned(),
        CardAuditExpectation {
            expected_mana_value: Some(2),
            exemption_override: Some(capped),
        },
    );
    let rep_card = base_creature("rep-card", "Seven Dwarves Sample");
    let cat_report = audit_card_catalog(&[rep_card], &exps).expect("repeatable card passes");
    assert_eq!(cat_report.repeatable_count, 1);
    assert_eq!(cat_report.basic_land_count, 0);
}

#[test]
fn mana_cost_color_identity_and_oracle_metadata_parsing() {
    // Hybrid, Phyrexian, colorless, variable X, and whitespace padding.
    let complex = parse_mana_cost("Complex", " {X} {2} {W/U} {B/P} {C} ").expect("valid complex");
    assert_eq!(
        complex.symbols,
        vec![
            ManaSymbol::VariableX,
            ManaSymbol::Generic(2),
            ManaSymbol::Hybrid(Color::White, Color::Blue),
            ManaSymbol::Phyrexian(Color::Black),
            ManaSymbol::Colorless,
        ]
    );
    let expected_ci = ColorIdentity::from_color(Color::White)
        .union(ColorIdentity::from_color(Color::Blue))
        .union(ColorIdentity::from_color(Color::Black));
    assert_eq!(complex.color_identity(), expected_ci);

    // Malformed mana costs fail closed.
    for bad in ["2U", "{2{U}", "{}", "{W/Z}", "{P/W}"] {
        assert!(
            matches!(
                parse_mana_cost("Bad", bad),
                Err(CardImportError::InvalidManaCost { .. })
            ),
            "expected InvalidManaCost for `{bad}`"
        );
    }

    // Invalid color identity and invalid type line fail closed.
    let bad_ci = r#"{
        "name": "Bad CI",
        "code": "BCI",
        "cards": [{ "name": "Odd", "colorIdentity": ["Z"], "typeLine": "Instant" }]
    }"#;
    assert!(matches!(
        parse_mtgjson_set_json(bad_ci),
        Err(CardImportError::InvalidColorIdentity { .. })
    ));

    let bad_type = r#"{
        "name": "Bad Type",
        "code": "BTY",
        "cards": [{ "name": "Empty", "typeLine": "Legendary" }]
    }"#;
    assert!(matches!(
        parse_mtgjson_set_json(bad_type),
        Err(CardImportError::InvalidTypeLine { .. })
    ));

    // Oracle clauses, en-dash subtype separator, and explicit planeswalker commander eligibility.
    let raw = concat!(
        r#"{"name":"Oracle Set","code":"ORC","cards":["#,
        r#"{"name":"Archon Walker","manaCost":"{3}{W}{B}","colorIdentity":["W","B"],"typeLine":"Legendary Planeswalker "#,
        "\u{2013}",
        r#" Archon","text":"Archon Walker can be your commander. Draw a card. Destroy target artifact or enchantment. Destroy target nonland permanent. Exile target creature. Exile target nonland permanent. Target opponent loses 3 life. You lose 2 life."}]}"#
    );
    let imported = parse_mtgjson_set_json(raw).expect("oracle set imports");
    assert_eq!(imported.blueprints.len(), 1);
    let bp = &imported.blueprints[0];
    assert_eq!(bp.id, CardDefId::new("orc-archon-walker"));
    assert_eq!(bp.type_line.subtypes, vec!["Archon".to_owned()]);
    assert!(bp.to_card_def().can_be_commander);
    assert!(bp.type_line.to_string().contains('\u{2014}'));
    assert_eq!(
        bp.effects,
        vec![
            EffectNode::DrawCards { count: 1 },
            EffectNode::DestroyTarget {
                filter: TargetFilter::ArtifactOrEnchantment,
            },
            EffectNode::DestroyTarget {
                filter: TargetFilter::NonlandPermanent,
            },
            EffectNode::ExileTarget {
                filter: TargetFilter::Creature,
            },
            EffectNode::ExileTarget {
                filter: TargetFilter::NonlandPermanent,
            },
            EffectNode::LoseLife { amount: 3 },
            EffectNode::LoseLife { amount: 2 },
        ]
    );
    // Only the commander-eligibility line is outside the subset effect AST.
    assert_eq!(imported.diagnostics.len(), 1);
    assert!(
        imported.diagnostics[0]
            .clause
            .contains("can be your commander")
    );
}

#[test]
fn color_identity_filtering_and_order_independent_digest_sensitivity() {
    let registry: CardRegistry = evergreen_staples();

    // Colorless filter returns exactly the 3 zero-identity staples.
    let colorless = registry.by_color_identity(ColorIdentity::EMPTY);
    assert_eq!(colorless.len(), 3);
    assert!(colorless.iter().all(|c| c.color_identity.is_empty()));

    // Five-color identity permits all 16 staples.
    let five_color = Color::ALL.into_iter().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    });
    assert_eq!(registry.by_color_identity(five_color).len(), 16);

    // Order-independent digest handles empty slice, permutations, and field sensitivity.
    let empty_digest = catalog_order_independent_digest(&[]);
    assert_eq!(empty_digest.len(), 16);
    assert_eq!(empty_digest, catalog_order_independent_digest(&[]));

    let a = base_creature("card-a", "Alpha");
    let mut b = base_creature("card-b", "Beta");
    b.color_identity =
        ColorIdentity::from_color(Color::White).union(ColorIdentity::from_color(Color::Blue));
    let d_ab = catalog_order_independent_digest(&[a.clone(), b.clone()]);
    let d_ba = catalog_order_independent_digest(&[b, a.clone()]);
    assert_eq!(d_ab, d_ba);

    let mut a_renamed = a.clone();
    a_renamed.name = "Alpha Revised".to_owned();
    assert_ne!(
        catalog_order_independent_digest(std::slice::from_ref(&a)),
        catalog_order_independent_digest(&[a_renamed])
    );

    let mut a_stats = a.clone();
    a_stats.power_toughness = Some((3, 3));
    assert_ne!(
        catalog_order_independent_digest(&[a]),
        catalog_order_independent_digest(&[a_stats])
    );
}
