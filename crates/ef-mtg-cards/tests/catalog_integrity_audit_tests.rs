//! Integration tests for `ef-mtg-cards` catalog integrity and WUBRG audit.

use std::collections::BTreeMap;

use ef_mtg_cards::{
    CARDS_AUDIT_KANI_HARNESS_COUNT, CardAuditExpectation, CardBlueprint, CardType, CardTypeLine,
    CatalogAuditError, SingletonExemption, Supertype, audit_card_catalog,
    audit_evergreen_staples_catalog, audit_single_card, catalog_order_independent_digest,
    evergreen_staples,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, ManaCost, ManaSymbol};

fn sample_creature() -> CardBlueprint {
    CardBlueprint {
        id: CardDefId("sample-bear".to_owned()),
        name: "Sample Bear".to_owned(),
        mana_cost: ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Green),
        ]),
        color_identity: ColorIdentity::from_color(Color::Green),
        type_line: CardTypeLine::new(vec![], vec![CardType::Creature], vec!["Bear".to_owned()]),
        power_toughness: Some((2, 2)),
        oracle_text: String::new(),
        keywords: vec![],
        effects: vec![],
        activated: vec![],
        triggered: vec![],
    }
}

#[test]
fn evergreen_staples_catalog_passes_audit_and_digest_is_order_independent() {
    let report = audit_evergreen_staples_catalog().expect("built-in staples pass audit");
    assert!(report.card_count >= 16);

    let forward: Vec<CardBlueprint> = evergreen_staples().all().cloned().collect();
    let mut reversed = forward.clone();
    reversed.reverse();
    assert_eq!(
        catalog_order_independent_digest(&forward),
        catalog_order_independent_digest(&reversed)
    );
    assert_eq!(
        report.order_independent_digest,
        catalog_order_independent_digest(&reversed)
    );
    assert_eq!(CARDS_AUDIT_KANI_HARNESS_COUNT, 2);
}

#[test]
fn audit_rejects_duplicates_bad_mv_stats_and_inconsistent_exemptions() {
    let mut bear = sample_creature();

    let dup_err = audit_card_catalog(&[bear.clone(), bear.clone()], &BTreeMap::new())
        .expect_err("duplicate card ids must fail closed");
    assert_eq!(
        dup_err,
        CatalogAuditError::DuplicateCardId {
            card_id: "sample-bear".to_owned(),
        }
    );

    let mv_err = audit_single_card(
        &bear,
        CardAuditExpectation {
            expected_mana_value: Some(5),
            exemption_override: None,
        },
    )
    .expect_err("mismatched mana value must fail closed");
    assert_eq!(
        mv_err,
        CatalogAuditError::InvalidManaValue {
            card_id: "sample-bear".to_owned(),
            actual_mv: 2,
            expected_mv: Some(5),
        }
    );

    bear.color_identity = ColorIdentity::EMPTY;
    let id_err = audit_single_card(&bear, CardAuditExpectation::default())
        .expect_err("cost color outside declared identity must fail closed");
    assert_eq!(
        id_err,
        CatalogAuditError::ManaCostIdentityMismatch {
            card_id: "sample-bear".to_owned(),
            cost_mask: Color::Green.bit(),
            declared_mask: 0,
        }
    );

    bear.color_identity = ColorIdentity::from_color(Color::Green);
    bear.power_toughness = Some((200, 2));
    let stat_err = audit_single_card(&bear, CardAuditExpectation::default())
        .expect_err("out-of-bounds stat must fail closed");
    assert_eq!(
        stat_err,
        CatalogAuditError::StatOutOfBounds {
            card_id: "sample-bear".to_owned(),
            power: 200,
            toughness: 2,
        }
    );

    bear.power_toughness = Some((2, 2));
    bear.type_line = CardTypeLine::new(
        vec![Supertype::Basic],
        vec![CardType::Land],
        vec!["Forest".to_owned()],
    );
    bear.mana_cost = ManaCost::default();
    let exemption_err = audit_single_card(
        &bear,
        CardAuditExpectation {
            expected_mana_value: None,
            exemption_override: Some(SingletonExemption::SingletonOnly),
        },
    )
    .expect_err("basic land cannot be overridden to singleton-only");
    assert_eq!(
        exemption_err,
        CatalogAuditError::InconsistentSingletonExemption {
            card_id: "sample-bear".to_owned(),
            exemption: SingletonExemption::SingletonOnly,
        }
    );
}
