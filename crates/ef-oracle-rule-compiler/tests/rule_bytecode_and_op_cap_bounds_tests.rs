//! Integration tests for bytecode instruction caps, jump-target offset
//! bounds, and fuel/op execution budget clamping in `ef-oracle-rule-compiler`.

use ef_oracle_rule_compiler::{
    BytecodeBoundsError, DEFAULT_BYTECODE_INSTRUCTION_CAP, DEFAULT_EXECUTION_FUEL,
    ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS, MAX_EXECUTION_FUEL, MIN_EXECUTION_FUEL,
    RULE_COMPILER_BOUNDS_KANI_HARNESS_COUNT, clamp_fuel_budget_pure, clamp_instruction_cap_pure,
    compile_card_rules, consume_fuel_step_pure, template_showcase_blueprints,
    validate_compiled_card_rule_count, validate_instruction_count_pure, validate_jump_target_pure,
    validate_jump_targets_slice,
};

#[test]
fn instruction_caps_and_jump_targets_fail_closed() {
    assert_eq!(RULE_COMPILER_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_instruction_cap_pure(0), 1);
    assert_eq!(
        clamp_instruction_cap_pure(DEFAULT_BYTECODE_INSTRUCTION_CAP),
        DEFAULT_BYTECODE_INSTRUCTION_CAP
    );
    assert_eq!(
        clamp_instruction_cap_pure(usize::MAX),
        MAX_BYTECODE_INSTRUCTIONS
    );

    assert_eq!(
        validate_instruction_count_pure(0, 16),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(validate_instruction_count_pure(16, 16), Ok(16));
    assert_eq!(
        validate_instruction_count_pure(17, 16),
        Err(BytecodeBoundsError::InstructionCountExceeded { count: 17, cap: 16 })
    );

    assert_eq!(
        validate_jump_target_pure(0, 0),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(validate_jump_target_pure(3, 4), Ok(3));
    assert_eq!(
        validate_jump_target_pure(4, 4),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 4, len: 4 })
    );
    assert_eq!(validate_jump_targets_slice(&[0, 1, 3], 4), Ok(3));
    assert_eq!(
        validate_jump_targets_slice(&[0, 4], 4),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 4, len: 4 })
    );
}

#[test]
fn fuel_and_op_budgets_conserve_exact_counts() {
    assert_eq!(clamp_fuel_budget_pure(0), MIN_EXECUTION_FUEL);
    assert_eq!(
        clamp_fuel_budget_pure(DEFAULT_EXECUTION_FUEL),
        DEFAULT_EXECUTION_FUEL
    );
    assert_eq!(clamp_fuel_budget_pure(u32::MAX), MAX_EXECUTION_FUEL);

    assert_eq!(consume_fuel_step_pure(10, 4), Ok(6));
    assert_eq!(
        consume_fuel_step_pure(3, 4),
        Err(BytecodeBoundsError::FuelExhausted {
            remaining: 3,
            cost: 4,
        })
    );

    let s0 = ExecutionBudgetState::new(10, 2);
    let s1 = s0.step_op_pure(4).expect("first op fits");
    assert_eq!(s1.fuel_remaining, 6);
    assert_eq!(s1.ops_executed, 1);
    let s2 = s1.step_op_pure(6).expect("second op fits");
    assert_eq!(s2.fuel_remaining, 0);
    assert_eq!(s2.ops_executed, 2);
    assert_eq!(
        s2.step_op_pure(0),
        Err(BytecodeBoundsError::OpBudgetExceeded {
            executed: 2,
            budget: 2,
        })
    );
}

#[test]
fn compiled_showcase_blueprints_fit_instruction_cap() {
    let blueprints = template_showcase_blueprints();
    assert!(!blueprints.is_empty());
    let mut validated = 0usize;
    for blueprint in &blueprints {
        let compiled = compile_card_rules(blueprint).expect("showcase blueprint compiles");
        if !compiled.rules.is_empty() {
            let count =
                validate_compiled_card_rule_count(&compiled, DEFAULT_BYTECODE_INSTRUCTION_CAP)
                    .expect("compiled showcase card rules must fit cap");
            assert!((1..=DEFAULT_BYTECODE_INSTRUCTION_CAP).contains(&count));
            validated += 1;
        }
    }
    assert!(validated > 0);
}
