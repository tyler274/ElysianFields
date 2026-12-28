#![forbid(unsafe_code)]
//! E2E tests for structured CR 700.2 modal spell parsing (`Choose one`, `Choose two`,
//! `Choose one or more`, `Entwine`, `Escalate`, and CR 700.2d repeat mode) in `ef-mtg-oracle`.

use ef_mtg_oracle::{OracleIr, compile_oracle_text, parse_modal_spell_text};

#[test]
fn parses_choose_one_two_one_or_more_and_repeat_modes() {
    let choose_one = "\
Choose one --
* Counter target spell.
* Return target permanent to its owner's hand.";
    let parsed_one =
        parse_modal_spell_text(&choose_one.replace("--", "-")).expect("choose one must parse");
    assert_eq!(parsed_one.min_modes, 1);
    assert_eq!(parsed_one.max_modes, 1);
    assert!(!parsed_one.allow_repeat);
    assert_eq!(parsed_one.entwine_cost, None);
    assert_eq!(parsed_one.escalate_cost, None);
    assert_eq!(parsed_one.modes.len(), 2);

    let choose_two_repeat = "\
Choose two. You may choose the same mode more than once.
- Target player draws a card.
- Target creature gets +2/+2 until end of turn.
- Deal 2 damage to any target.";
    let parsed_two = parse_modal_spell_text(choose_two_repeat).expect("choose two must parse");
    assert_eq!(parsed_two.min_modes, 2);
    assert_eq!(parsed_two.max_modes, 2);
    assert!(parsed_two.allow_repeat);
    assert_eq!(parsed_two.modes.len(), 3);

    let one_or_more_inline =
        "Choose one or more (pick at least one) - Draw a card; Destroy target artifact.";
    let parsed_inline =
        parse_modal_spell_text(one_or_more_inline).expect("inline choose one or more must parse");
    assert_eq!(parsed_inline.min_modes, 1);
    assert_eq!(parsed_inline.max_modes, 2);
    assert_eq!(
        parsed_inline.modes,
        vec![
            "Draw a card".to_owned(),
            "Destroy target artifact.".to_owned()
        ]
    );

    assert_eq!(
        parse_modal_spell_text("Flying, vigilance.\nDraw a card."),
        None
    );
}

#[test]
fn parses_entwine_and_escalate_costs_and_compiles_with_zero_fallbacks() {
    let entwine_text = "\
Choose one -
* Destroy target nonbasic land.
* Destroy all artifacts.
Entwine {2} (Choose both if you pay the entwine cost.)";
    let entwine = parse_modal_spell_text(entwine_text).expect("entwine spell must parse");
    assert_eq!(entwine.min_modes, 1);
    assert_eq!(entwine.max_modes, 2);
    assert_eq!(entwine.entwine_cost.as_deref(), Some("{2}"));
    assert_eq!(entwine.escalate_cost, None);
    assert_eq!(entwine.modes.len(), 2);

    let (entwine_ir, entwine_metrics) = compile_oracle_text(entwine_text);
    assert_eq!(entwine_metrics.fallback_clauses, 0);
    assert!(
        entwine_ir
            .iter()
            .any(|node| matches!(node, OracleIr::ModalSpec { options } if options.len() == 2))
    );
    assert!(
        entwine_ir
            .iter()
            .any(|node| matches!(node, OracleIr::CostSpec(s) if s.starts_with("Entwine {2}")))
    );

    let escalate_text = "\
Escalate {1} (Pay this cost for each mode chosen beyond the first.)
Choose one or more -
* Deal 4 damage to target creature.
* Target opponent discards two cards.
* Create a 2/2 red Elemental creature token.";
    let escalate = parse_modal_spell_text(escalate_text).expect("escalate spell must parse");
    assert_eq!(escalate.min_modes, 1);
    assert_eq!(escalate.max_modes, 3);
    assert_eq!(escalate.entwine_cost, None);
    assert_eq!(escalate.escalate_cost.as_deref(), Some("{1}"));
    assert_eq!(escalate.modes.len(), 3);

    let (escalate_ir, escalate_metrics) = compile_oracle_text(escalate_text);
    assert_eq!(escalate_metrics.fallback_clauses, 0);
    assert!(
        escalate_ir
            .iter()
            .any(|node| matches!(node, OracleIr::ModalSpec { options } if options.len() == 3))
    );
    assert!(
        escalate_ir
            .iter()
            .any(|node| matches!(node, OracleIr::CostSpec(s) if s.starts_with("Escalate {1}")))
    );
}
