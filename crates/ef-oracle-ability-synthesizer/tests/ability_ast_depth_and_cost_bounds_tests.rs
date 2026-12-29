//! Integration tests for `ef_oracle_ability_synthesizer::ability_ast_depth_and_cost_bounds`.

use ef_oracle_ability_synthesizer::{
    ABILITY_SYNTH_BOUNDS_KANI_HARNESS_COUNT, AbilitySynthBoundsError, AstBudgetState,
    DEFAULT_AST_NODE_BUDGET, DEFAULT_MAX_AST_DEPTH, MAX_AST_DEPTH, MAX_AST_NODE_BUDGET,
    MAX_SYNTH_MANA_VALUE, MIN_AST_DEPTH, MIN_AST_NODE_BUDGET, ManaCostPips, OracleCardInput,
    clamp_ast_depth, clamp_ast_node_budget, clamp_max_ast_depth, synthesize_card_ir,
    validate_ast_step, validate_compiled_ir_node_budget, validate_mana_cost_synthesis,
};

#[test]
fn ast_depth_and_node_budget_clamping_enforce_fail_closed_steps() {
    assert_eq!(ABILITY_SYNTH_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_max_ast_depth(0), MIN_AST_DEPTH);
    assert_eq!(clamp_max_ast_depth(u32::MAX), MAX_AST_DEPTH);
    assert_eq!(clamp_ast_depth(u32::MAX, 12), 12);
    assert_eq!(clamp_ast_node_budget(0), MIN_AST_NODE_BUDGET);
    assert_eq!(clamp_ast_node_budget(u64::MAX), MAX_AST_NODE_BUDGET);

    let state = AstBudgetState::new(2, 2);
    let s1 = state.enter_node().expect("first node");
    assert_eq!(s1.depth, 1);
    assert_eq!(s1.nodes_used, 1);
    let s2 = s1.enter_node().expect("second node");
    assert_eq!(s2.depth, 2);
    assert_eq!(s2.nodes_used, 2);
    assert_eq!(
        s2.enter_node(),
        Err(AbilitySynthBoundsError::AstDepthExceeded {
            depth: 3,
            max_depth: 2,
        })
    );

    assert_eq!(
        validate_ast_step(0, 2, 10, 2),
        Err(AbilitySynthBoundsError::AstNodeBudgetExceeded {
            nodes: 3,
            budget: 2,
        })
    );

    let card = OracleCardInput::new(
        "Test Sage",
        "Creature - Wizard",
        "Flying. When Test Sage enters the battlefield, draw a card.",
    );
    let ir = synthesize_card_ir(&card);
    let nodes = validate_compiled_ir_node_budget(&ir, DEFAULT_AST_NODE_BUDGET)
        .expect("sample card IR fits default budget");
    assert!(nodes >= 2);
    const { assert!(DEFAULT_MAX_AST_DEPTH <= MAX_AST_DEPTH) };
}

#[test]
fn mana_cost_synthesis_checks_overflow_and_ceiling() {
    let pips = ManaCostPips {
        generic: 2,
        blue: 2,
        red: 1,
        ..ManaCostPips::default()
    };
    assert_eq!(pips.colored_pip_count_checked(), Ok(3));
    assert_eq!(validate_mana_cost_synthesis(pips, 10), Ok(5));
    assert_eq!(
        validate_mana_cost_synthesis(pips, 4),
        Err(AbilitySynthBoundsError::ManaValueExceeded {
            mana_value: 5,
            max_mana_value: 4,
        })
    );

    let overflow = ManaCostPips {
        white: u32::MAX,
        blue: 1,
        ..ManaCostPips::default()
    };
    assert_eq!(
        validate_mana_cost_synthesis(overflow, u32::MAX),
        Err(AbilitySynthBoundsError::ManaCostOverflow)
    );

    let too_high = ManaCostPips {
        generic: MAX_SYNTH_MANA_VALUE + 1,
        ..ManaCostPips::default()
    };
    assert_eq!(
        validate_mana_cost_synthesis(too_high, u32::MAX),
        Err(AbilitySynthBoundsError::ManaValueExceeded {
            mana_value: MAX_SYNTH_MANA_VALUE + 1,
            max_mana_value: MAX_SYNTH_MANA_VALUE,
        })
    );
}
