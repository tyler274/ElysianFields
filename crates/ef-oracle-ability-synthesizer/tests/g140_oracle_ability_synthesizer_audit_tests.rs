#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    AtomicEffect, OracleCardInput, WipeAction, compute_ir_digest, extract_effects_from_text,
    normalize_oracle_text, parse_single_keyword, synthesize_card_ir,
};

#[test]
fn ir_digest_prevents_field_delimiter_collisions() {
    let mut a = synthesize_card_ir(&OracleCardInput::new(
        "Alpha\x1fBeta",
        "Artifact",
        "Counter target spell.",
    ));
    a.mana_cost = "Gamma".to_owned();

    let mut b = synthesize_card_ir(&OracleCardInput::new(
        "Alpha",
        "Artifact",
        "Counter target spell.",
    ));
    b.mana_cost = "Beta\x1fGamma".to_owned();

    assert_ne!(compute_ir_digest(&a), compute_ir_digest(&b));
}

#[test]
fn board_wipe_strips_prefix_only_once() {
    let effects = extract_effects_from_text("Destroy all destroy all creatures.");
    assert_eq!(effects.len(), 1);
    assert!(matches!(
        &effects[0],
        AtomicEffect::BoardWipe {
            filter,
            action: WipeAction::Destroy,
            cant_regenerate: false,
        } if filter == "destroy all creatures"
    ));

    let exile = extract_effects_from_text("Exile all exile all artifacts.");
    assert_eq!(exile.len(), 1);
    assert!(matches!(
        &exile[0],
        AtomicEffect::BoardWipe {
            filter,
            action: WipeAction::Exile,
            ..
        } if filter == "exile all artifacts"
    ));

    let bounce =
        extract_effects_from_text("Return all return all permanents to their owners' hands.");
    assert_eq!(bounce.len(), 1);
    assert!(matches!(
        &bounce[0],
        AtomicEffect::BoardWipe {
            filter,
            action: WipeAction::Bounce,
            ..
        } if filter == "return all permanents"
    ));
}

#[test]
fn unicode_and_empty_inputs_never_panic_or_loop() {
    assert!(parse_single_keyword("w\u{00e9}rd").is_none());
    assert!(parse_single_keyword("ward\u{2014}{2}").is_some());
    assert!(parse_single_keyword("companion\u{2014}test").is_some());
    assert!(parse_single_keyword("cycling\u{2014}{2}").is_some());
    assert!(parse_single_keyword("equip\u{2014}{1}").is_some());
    assert!(parse_single_keyword("flashback\u{2014}{1}{U}").is_some());

    let norm = normalize_oracle_text(
        "\u{00c9}lise, Archmage",
        "\u{00c9}lise deals 3 damage to any target. +9999999999999: Draw a card.",
    );
    assert!(norm.contains('~'));

    let ir = synthesize_card_ir(&OracleCardInput::new(
        "Unicode Edge",
        "Instant",
        "Choose two \u{2014}\n\u{2022} Draw a card.\n\u{2022} Scry 1.",
    ));
    assert_eq!(ir.modals.len(), 1);
    assert_eq!(ir.modals[0].modes.len(), 2);

    let overflow_pw = synthesize_card_ir(&OracleCardInput::new(
        "Overflow PW",
        "Planeswalker",
        "+99999999999999999999999: Draw a card.",
    ));
    assert!(overflow_pw.activated.is_empty());
}
