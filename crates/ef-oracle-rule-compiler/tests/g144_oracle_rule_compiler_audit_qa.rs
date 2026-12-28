#![forbid(unsafe_code)]

use ef_oracle_rule_compiler::{
    BytecodeBoundsError, ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS, MAX_EXECUTION_FUEL,
    MIN_EXECUTION_FUEL, OracleToken, clamp_fuel_budget_pure, clamp_instruction_cap_pure,
    consume_fuel_step_pure, tokenize_oracle_line, tokenize_oracle_line_strict,
    validate_instruction_count_pure, validate_jump_target_pure,
};

#[test]
fn tokenizer_strips_control_invisible_and_bidi_chars_inside_braces() {
    let hostile =
        "{T\u{0000}\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2060}\u{FEFF}}: Draw a card.";
    let tokens = tokenize_oracle_line(hostile);
    assert_eq!(tokens.first(), Some(&OracleToken::Symbol("T".to_owned())));
    assert!(tokenize_oracle_line_strict("{T}: ok").is_ok());
    assert!(tokenize_oracle_line_strict("{unclosed").is_err());
    assert!(tokenize_oracle_line_strict("bad}").is_err());
    assert!(tokenize_oracle_line_strict("{{nested}}").is_err());
}

#[test]
fn bytecode_instruction_caps_jump_targets_and_fuel_fail_closed() {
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
        validate_instruction_count_pure(11, 10),
        Err(BytecodeBoundsError::InstructionCountExceeded { count: 11, cap: 10 })
    );
    assert_eq!(
        validate_jump_target_pure(0, 0),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(
        validate_jump_target_pure(4, 4),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 4, len: 4 })
    );

    assert_eq!(clamp_fuel_budget_pure(0), MIN_EXECUTION_FUEL);
    assert_eq!(clamp_fuel_budget_pure(u32::MAX), MAX_EXECUTION_FUEL);
    assert_eq!(
        consume_fuel_step_pure(5, 6),
        Err(BytecodeBoundsError::FuelExhausted {
            remaining: 5,
            cost: 6,
        })
    );

    let budget = ExecutionBudgetState::new(10, 1);
    let after = budget.step_op_pure(4).expect("first op ok");
    assert_eq!(after.fuel_remaining, 6);
    assert_eq!(
        after.step_op_pure(1),
        Err(BytecodeBoundsError::OpBudgetExceeded {
            executed: 1,
            budget: 1,
        })
    );
}
