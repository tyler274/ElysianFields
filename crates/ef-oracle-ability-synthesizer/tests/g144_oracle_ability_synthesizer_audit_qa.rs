#![forbid(unsafe_code)]
//! G144.85 QA suite for `ef-oracle-ability-synthesizer`.
//!
//! Covers control and invisible/bidi character stripping during Oracle text
//! normalization plus AST depth, node-budget, and mana-value synthesis bounds.

use ef_oracle_ability_synthesizer::{
    AbilitySynthBoundsError, AstBudgetState, KeywordAbility, MAX_AST_DEPTH, MAX_AST_NODE_BUDGET,
    MAX_SYNTH_MANA_VALUE, ManaCostPips, OracleCardInput, normalize_oracle_text, synthesize_card_ir,
    validate_compiled_ir_node_budget, validate_mana_cost_synthesis,
};

#[test]
fn oracle_normalizer_strips_control_and_invisible_bidi_chars() {
    let raw = "F\u{200B}ly\u{00AD}ing, \u{202E}haste\x00\x1b\nDraw\u{FEFF} a \u{180E}card.";
    let normalized = normalize_oracle_text("Sky Runner", raw);
    assert!(normalized.is_ascii());
    assert!(!normalized.contains('\0'));
    assert!(!normalized.contains('\x1b'));
    assert_eq!(normalized, "Flying, haste\nDraw a card.");

    let ir = synthesize_card_ir(&OracleCardInput::new("Sky Runner", "Creature", raw));
    assert!(ir.keywords.contains(&KeywordAbility::Flying));
    assert!(ir.keywords.contains(&KeywordAbility::Haste));
    assert!(!ir.spell_effects.is_empty());
    assert!(ir.unsupported_clauses.is_empty());
}

#[test]
fn ast_depth_node_budget_and_mana_synthesis_fail_closed() {
    let mut state = AstBudgetState::new(u32::MAX, u64::MAX);
    assert_eq!(state.max_depth, MAX_AST_DEPTH);
    assert_eq!(state.node_budget, MAX_AST_NODE_BUDGET);
    state = state.enter_node().expect("first step ok");
    assert_eq!(state.depth, 1);
    assert_eq!(state.nodes_used, 1);

    let capped = AstBudgetState::new(1, 10)
        .enter_node()
        .expect("depth 1 allowed");
    assert!(matches!(
        capped.enter_node(),
        Err(AbilitySynthBoundsError::AstDepthExceeded {
            depth: 2,
            max_depth: 1
        })
    ));

    let ir = synthesize_card_ir(&OracleCardInput::new(
        "Simple",
        "Instant",
        "Draw a card. Scry 1.",
    ));
    assert!(matches!(
        validate_compiled_ir_node_budget(&ir, 1),
        Err(AbilitySynthBoundsError::AstNodeBudgetExceeded { .. })
    ));

    let overflow_pips = ManaCostPips {
        generic: u32::MAX,
        blue: 1,
        ..ManaCostPips::default()
    };
    assert_eq!(
        validate_mana_cost_synthesis(overflow_pips, u32::MAX),
        Err(AbilitySynthBoundsError::ManaCostOverflow)
    );
    let huge_pips = ManaCostPips {
        generic: MAX_SYNTH_MANA_VALUE + 1,
        ..ManaCostPips::default()
    };
    assert_eq!(
        validate_mana_cost_synthesis(huge_pips, u32::MAX),
        Err(AbilitySynthBoundsError::ManaValueExceeded {
            mana_value: MAX_SYNTH_MANA_VALUE + 1,
            max_mana_value: MAX_SYNTH_MANA_VALUE,
        })
    );
}
