#![forbid(unsafe_code)]
//! G143.58 QA suite for `ef-oracle-rule-compiler`: self-name normalization, strict
//! tokenization error guards, bytecode/fuel budget conservation, and deterministic
//! showcase compilation digests.

use ef_mtg_card_factory::CardBlueprintInput;
use ef_mtg_oracle::CardLayout;
use ef_oracle_rule_compiler::{
    BytecodeBoundsError, CARDNAME_TOKEN, ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS,
    MAX_EXECUTION_FUEL, MIN_EXECUTION_FUEL, OracleCompilerError, clamp_fuel_budget_pure,
    clamp_instruction_cap_pure, compile_card_rules, consume_fuel_step_pure, normalize_self_name,
    run_oracle_rule_compiler_showcase, tokenize_oracle_line_strict,
    validate_compiled_card_rule_count, validate_instruction_count_pure, validate_jump_target_pure,
    validate_jump_targets_slice,
};

#[test]
fn tokenizer_normalizer_and_modal_guards_are_strict_and_deterministic() {
    let norm = normalize_self_name(
        "Astral Vanguard, Sky Captain",
        "Whenever Astral Vanguard enters, ~ deals 2 damage to any target.",
    );
    assert!(norm.contains(CARDNAME_TOKEN));
    assert!(!norm.contains("Astral Vanguard"));

    assert!(matches!(
        tokenize_oracle_line_strict("Tap {T: Add {U}."),
        Err(OracleCompilerError::MalformedSymbolBrace { .. })
    ));
    assert!(matches!(
        tokenize_oracle_line_strict("Draw a card }."),
        Err(OracleCompilerError::UnexpectedClosingBrace { .. })
    ));

    let empty_modal = CardBlueprintInput {
        card_name: "Empty Modal".to_owned(),
        set_code: "QA".to_owned(),
        type_line: "Sorcery".to_owned(),
        mana_cost: Some("{1}{U}".to_owned()),
        oracle_text: "Choose one -".to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    };
    assert!(matches!(
        compile_card_rules(&empty_modal),
        Err(OracleCompilerError::EmptyModalOptions { .. })
    ));

    let sample = CardBlueprintInput {
        card_name: "Solar Sentinel".to_owned(),
        set_code: "QA".to_owned(),
        type_line: "Creature - Construct".to_owned(),
        mana_cost: Some("{2}{W}".to_owned()),
        oracle_text: "Flying\nWhen Solar Sentinel enters, draw a card.".to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: vec!["Flying".to_owned()],
        has_back_face: false,
    };
    let a = compile_card_rules(&sample).expect("compile a");
    let b = compile_card_rules(&sample).expect("compile b");
    assert_eq!(a, b);
    assert!(validate_compiled_card_rule_count(&a, 16).is_ok());
    assert!(matches!(
        validate_compiled_card_rule_count(&a, 1),
        Err(BytecodeBoundsError::InstructionCountExceeded { .. })
    ));
}

#[test]
fn bytecode_instruction_jump_and_fuel_budgets_conserve_bounds() {
    assert_eq!(clamp_instruction_cap_pure(0), 1);
    assert_eq!(
        clamp_instruction_cap_pure(usize::MAX),
        MAX_BYTECODE_INSTRUCTIONS
    );
    assert_eq!(
        validate_instruction_count_pure(0, 10),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(
        validate_jump_target_pure(0, 0),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(
        validate_jump_target_pure(4, 4),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 4, len: 4 })
    );
    assert_eq!(validate_jump_targets_slice(&[0, 1, 3], 4), Ok(3));
    assert_eq!(
        validate_jump_targets_slice(&[0, 4], 4),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 4, len: 4 })
    );

    assert_eq!(clamp_fuel_budget_pure(0), MIN_EXECUTION_FUEL);
    assert_eq!(clamp_fuel_budget_pure(u32::MAX), MAX_EXECUTION_FUEL);
    assert_eq!(
        consume_fuel_step_pure(10, 11),
        Err(BytecodeBoundsError::FuelExhausted {
            remaining: 10,
            cost: 11,
        })
    );

    let mut budget = ExecutionBudgetState::new(10, 2);
    budget = budget.step_op_pure(4).expect("op 1");
    assert_eq!(budget.ops_executed, 1);
    assert_eq!(budget.fuel_remaining, 6);
    budget = budget.step_op_pure(6).expect("op 2");
    assert_eq!(budget.ops_executed, 2);
    assert_eq!(budget.fuel_remaining, 0);
    assert_eq!(
        budget.step_op_pure(0),
        Err(BytecodeBoundsError::OpBudgetExceeded {
            executed: 2,
            budget: 2,
        })
    );
}

#[test]
fn showcase_report_is_deterministic_and_pure_ascii() {
    let r1 = run_oracle_rule_compiler_showcase();
    let r2 = run_oracle_rule_compiler_showcase();
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.showcase_clean_count, r2.showcase_clean_count);
    assert!(r1.showcase_clean_count > 0);
    assert!(r1.digest_hex.is_ascii());
    assert_eq!(r1.digest_hex.len(), 16);
}
