//! Integration tests for
//! `ef_mtg_oracle::oracle_cost_and_trigger_parser_bounds`.

use ef_mtg_oracle::{
    MAX_GENERIC_PIP_VALUE, MAX_MANA_COST_BYTES, MAX_MANA_COST_TOKENS, ManaCostBoundsError,
    ORACLE_COST_TRIGGER_KANI_HARNESS_COUNT, OracleTriggerKind, classify_oracle_triggers_bounded,
    cost_envelope_valid_pure, mana_pip_value_pure, parse_mana_cost_bounded,
    trigger_mask_from_kind_pure,
};

#[test]
fn bounded_mana_cost_parser_handles_hybrid_phyrexian_x_and_rejects_caps() {
    assert_eq!(ORACLE_COST_TRIGGER_KANI_HARNESS_COUNT, 2);
    assert!(cost_envelope_valid_pure(10, 4, 1, 1, 1));
    assert!(!cost_envelope_valid_pure(
        MAX_MANA_COST_BYTES + 1,
        1,
        0,
        0,
        0
    ));
    assert_eq!(mana_pip_value_pure(0, 250), MAX_GENERIC_PIP_VALUE);
    assert_eq!(mana_pip_value_pure(5, 10), 0);

    let parsed = parse_mana_cost_bounded("{X}{2}{W/U}{2/B}{G/P}{C}").expect("valid cost");
    assert_eq!(parsed.tokens.len(), 6);
    assert_eq!(parsed.mana_value, 7);
    assert_eq!(parsed.x_pips, 1);
    assert_eq!(parsed.hybrid_pips, 2);
    assert_eq!(parsed.phyrexian_pips, 1);

    assert!(matches!(
        parse_mana_cost_bounded("{100}"),
        Err(ManaCostBoundsError::GenericOutOfRange { value: 100 })
    ));
    assert!(matches!(
        parse_mana_cost_bounded("{X}{X}{X}{X}{X}"),
        Err(ManaCostBoundsError::XPipCapExceeded { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded("{W"),
        Err(ManaCostBoundsError::UnbalancedBraces)
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&"{W}".repeat(MAX_MANA_COST_TOKENS + 1)),
        Err(ManaCostBoundsError::TooManyTokens { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&"{1}".repeat(MAX_MANA_COST_BYTES)),
        Err(ManaCostBoundsError::CostTooLong { .. })
    ));
}

#[test]
fn deterministic_trigger_keyword_classifier_detects_all_six_classes() {
    let text = "When this creature enters the battlefield, draw a card. \
        At the beginning of your upkeep, scry 1. \
        Whenever you cast a spell, gain 1 life. \
        Whenever ~ attacks, create a Treasure token. \
        When ~ dies, return it at the beginning of your end step.";
    let res = classify_oracle_triggers_bounded(text).expect("valid oracle text");
    assert_eq!(
        res.kinds,
        vec![
            OracleTriggerKind::Etb,
            OracleTriggerKind::Dies,
            OracleTriggerKind::Attack,
            OracleTriggerKind::Upkeep,
            OracleTriggerKind::EndStep,
            OracleTriggerKind::Cast,
        ]
    );
    assert_eq!(res.bitmask, 0b0011_1111);
    assert_eq!(trigger_mask_from_kind_pure(6), 0);

    let vanilla = classify_oracle_triggers_bounded("Flying, vigilance.").expect("vanilla ok");
    assert!(vanilla.kinds.is_empty());
    assert_eq!(vanilla.bitmask, 0);
}
