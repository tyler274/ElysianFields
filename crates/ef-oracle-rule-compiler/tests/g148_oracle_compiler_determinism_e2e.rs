//! Deterministic E2E tests for `ef-oracle-rule-compiler` IR determinism and fail-closed bounds.

#![forbid(unsafe_code)]

use ef_mtg_card_factory::CardBlueprintInput;
use ef_mtg_oracle::CardLayout;
use ef_oracle_rule_compiler::{
    BytecodeBoundsError, CompilationStatus, ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS,
    MAX_EXECUTION_FUEL, MIN_EXECUTION_FUEL, OracleCompilerError, OracleRuleCompilerReport,
    UnsupportedReason, clamp_fuel_budget_pure, clamp_instruction_cap_pure, compile_card_rules,
    run_oracle_rule_compiler_showcase, run_oracle_rule_compiler_showcase_json,
    template_showcase_blueprints, tokenize_oracle_line_strict, validate_compiled_card_rule_count,
    validate_instruction_count_pure, validate_jump_target_pure, validate_jump_targets_slice,
};

fn bp(name: &str, oracle_text: &str) -> CardBlueprintInput {
    CardBlueprintInput {
        card_name: name.to_owned(),
        set_code: "TST".to_owned(),
        type_line: "Sorcery".to_owned(),
        mana_cost: Some("{1}{U}".to_owned()),
        oracle_text: oracle_text.to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    }
}

#[test]
fn showcase_and_template_compilations_are_byte_deterministic() {
    let report_a = run_oracle_rule_compiler_showcase();
    let report_b = run_oracle_rule_compiler_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.schema_version, 1);
    assert_eq!(report_a.digest_hex.len(), 16);
    assert!(report_a.digest_hex.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(!report_a.showcase_cards.is_empty());

    let json_a = run_oracle_rule_compiler_showcase_json().expect("json_a");
    let json_b = run_oracle_rule_compiler_showcase_json().expect("json_b");
    assert_eq!(json_a, json_b);
    let roundtrip: OracleRuleCompilerReport = serde_json::from_str(&json_a).expect("roundtrip");
    assert_eq!(roundtrip, report_a);

    for template in template_showcase_blueprints() {
        let first = compile_card_rules(&template).expect("first compile");
        let second = compile_card_rules(&template).expect("second compile");
        assert_eq!(
            first, second,
            "non-deterministic IR for {}",
            template.card_name
        );
        let serialized = serde_json::to_string(&first).expect("serialize compiled card");
        let decoded = serde_json::from_str(&serialized).expect("deserialize compiled card");
        assert_eq!(first, decoded);
    }
}

#[test]
fn malformed_and_unsupported_clauses_fail_closed_with_diagnostics() {
    assert!(matches!(
        compile_card_rules(&bp("   ", "Draw a card.")),
        Err(OracleCompilerError::EmptyCardName)
    ));
    assert!(matches!(
        compile_card_rules(&bp("Empty Modal", "Choose one \u{2014}")),
        Err(OracleCompilerError::EmptyModalOptions { .. })
    ));
    assert!(matches!(
        tokenize_oracle_line_strict("Add {R"),
        Err(OracleCompilerError::MalformedSymbolBrace { .. })
    ));
    assert!(matches!(
        tokenize_oracle_line_strict("Add R}"),
        Err(OracleCompilerError::UnexpectedClosingBrace { .. })
    ));

    let mixed = compile_card_rules(&bp(
        "Chaos Probe",
        "Draw a card.\nAdd {R to your mana pool.\nFlip a coin.\n(Reminder text only.)\nZzyzx frobnicate the hypercube.",
    ))
    .expect("mixed card returns structured fallback diagnostics");
    assert_eq!(mixed.status, CompilationStatus::Partial);
    assert_eq!(mixed.unsupported_clauses.len(), 4);

    let reasons: Vec<UnsupportedReason> =
        mixed.unsupported_clauses.iter().map(|u| u.reason).collect();
    assert!(reasons.contains(&UnsupportedReason::MalformedSymbolBrace));
    assert!(reasons.contains(&UnsupportedReason::ExternalOrMetaRule));
    assert!(reasons.contains(&UnsupportedReason::EmptyAfterNormalization));
    assert!(reasons.contains(&UnsupportedReason::UnrecognizedClause));

    let all_bad = compile_card_rules(&bp("Gibberish Spell", "Zzyzx frobnicate the hypercube."))
        .expect("unrecognized clause returns Fallback status");
    assert_eq!(all_bad.status, CompilationStatus::Fallback);
    assert_eq!(all_bad.unsupported_clauses.len(), 1);
}

#[test]
fn bytecode_op_cap_jump_and_fuel_bounds_fail_closed() {
    assert_eq!(clamp_instruction_cap_pure(0), 1);
    assert_eq!(
        clamp_instruction_cap_pure(MAX_BYTECODE_INSTRUCTIONS + 99),
        MAX_BYTECODE_INSTRUCTIONS
    );
    assert_eq!(
        validate_instruction_count_pure(0, 16),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(
        validate_instruction_count_pure(17, 16),
        Err(BytecodeBoundsError::InstructionCountExceeded { count: 17, cap: 16 })
    );
    assert_eq!(validate_instruction_count_pure(16, 16), Ok(16));

    assert_eq!(
        validate_jump_target_pure(0, 0),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(
        validate_jump_target_pure(4, 4),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 4, len: 4 })
    );
    assert_eq!(validate_jump_targets_slice(&[0, 1, 3], 4), Ok(3));

    assert_eq!(clamp_fuel_budget_pure(0), MIN_EXECUTION_FUEL);
    assert_eq!(
        clamp_fuel_budget_pure(MAX_EXECUTION_FUEL + 50),
        MAX_EXECUTION_FUEL
    );

    let budget = ExecutionBudgetState::new(10, 2);
    let s1 = budget.step_op_pure(6).expect("step 1");
    assert_eq!(s1.fuel_remaining, 4);
    assert_eq!(s1.ops_executed, 1);
    assert_eq!(
        s1.step_op_pure(5),
        Err(BytecodeBoundsError::FuelExhausted {
            remaining: 4,
            cost: 5,
        })
    );
    let s2 = s1.step_op_pure(4).expect("step 2");
    assert_eq!(
        s2.step_op_pure(0),
        Err(BytecodeBoundsError::OpBudgetExceeded {
            executed: 2,
            budget: 2,
        })
    );

    let compiled = compile_card_rules(&bp("Dual Draw", "Draw a card.\nDraw a card."))
        .expect("compiled dual draw");
    assert_eq!(validate_compiled_card_rule_count(&compiled, 10), Ok(2));
    assert_eq!(
        validate_compiled_card_rule_count(&compiled, 1),
        Err(BytecodeBoundsError::InstructionCountExceeded { count: 2, cap: 1 })
    );
}
