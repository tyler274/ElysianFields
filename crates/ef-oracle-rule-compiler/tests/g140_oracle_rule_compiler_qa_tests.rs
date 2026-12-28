//! Integration QA contracts for `ef-oracle-rule-compiler`:
//! malformed Oracle rule rejection, bytecode instruction/jump/fuel bounds,
//! and deterministic IR compilation & corpus audit digests.

#![forbid(unsafe_code)]

use ef_mtg_card_factory::CardBlueprintInput;
use ef_mtg_oracle::CardLayout;
use ef_oracle_rule_compiler::{
    BytecodeBoundsError, CARDNAME_TOKEN, ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS,
    MAX_EXECUTION_FUEL, MIN_EXECUTION_FUEL, OracleCompilerError, OracleRuleCompilerReport,
    clamp_fuel_budget_pure, clamp_instruction_cap_pure, compile_card_rules, consume_fuel_step_pure,
    normalize_self_name, run_oracle_rule_compiler_showcase, run_oracle_rule_compiler_showcase_json,
    template_showcase_blueprints, tokenize_oracle_line_strict, validate_compiled_card_rule_count,
    validate_instruction_count_pure, validate_jump_target_pure, validate_jump_targets_slice,
};

#[test]
fn malformed_rule_tokenization_and_empty_card_fail_closed() {
    let empty_name = CardBlueprintInput {
        card_name: "   ".to_owned(),
        set_code: "QA".to_owned(),
        type_line: "Instant".to_owned(),
        mana_cost: Some("{R}".to_owned()),
        oracle_text: "Deal 3 damage to any target.".to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    };
    assert!(matches!(
        compile_card_rules(&empty_name),
        Err(OracleCompilerError::EmptyCardName)
    ));

    assert!(matches!(
        tokenize_oracle_line_strict("{T: Add {G}."),
        Err(OracleCompilerError::MalformedSymbolBrace { .. })
    ));
    assert!(matches!(
        tokenize_oracle_line_strict("Add {G}}."),
        Err(OracleCompilerError::UnexpectedClosingBrace { .. })
    ));

    for bare_header in ["Choose one \u{2014}", "Choose one -", "Choose one"] {
        let empty_modal = CardBlueprintInput {
            card_name: "Broken Modal".to_owned(),
            set_code: "QA".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{1}{U}".to_owned()),
            oracle_text: bare_header.to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        };
        assert!(
            matches!(
                compile_card_rules(&empty_modal),
                Err(OracleCompilerError::EmptyModalOptions { .. })
            ),
            "expected EmptyModalOptions for {bare_header:?}"
        );
    }

    let tokens = tokenize_oracle_line_strict("{T}: Add {U}.").expect("well-formed line tokenizes");
    assert!(!tokens.is_empty());
    let normalized = normalize_self_name("Solar Lancer", "Solar Lancer deals 2 damage.");
    assert!(normalized.contains(CARDNAME_TOKEN));
}

#[test]
fn bytecode_instruction_cap_jump_targets_and_fuel_budget_bounds() {
    assert_eq!(clamp_instruction_cap_pure(0), 1);
    assert_eq!(
        clamp_instruction_cap_pure(usize::MAX),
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
        validate_jump_target_pure(5, 5),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 5, len: 5 })
    );
    assert_eq!(validate_jump_target_pure(4, 5), Ok(4));
    assert_eq!(validate_jump_targets_slice(&[0, 2, 4], 5), Ok(3));
    assert_eq!(
        validate_jump_targets_slice(&[0, 5], 5),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 5, len: 5 })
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
    assert_eq!(consume_fuel_step_pure(5, 3), Ok(2));

    let state = ExecutionBudgetState::new(10, 2);
    let s1 = state.step_op_pure(4).expect("first op succeeds");
    assert_eq!(s1.ops_executed, 1);
    assert_eq!(s1.fuel_remaining, 6);
    assert_eq!(
        s1.step_op_pure(7),
        Err(BytecodeBoundsError::FuelExhausted {
            remaining: 6,
            cost: 7,
        })
    );
    let s2 = s1.step_op_pure(6).expect("second op drains fuel cleanly");
    assert_eq!(
        s2.step_op_pure(0),
        Err(BytecodeBoundsError::OpBudgetExceeded {
            executed: 2,
            budget: 2,
        })
    );

    for bp in template_showcase_blueprints() {
        let compiled = compile_card_rules(&bp).expect("showcase blueprint compiles");
        if !compiled.rules.is_empty() {
            assert!(validate_compiled_card_rule_count(&compiled, 64).is_ok());
        }
    }
}

#[test]
fn showcase_compilation_and_corpus_audit_determinism() {
    let report_a = run_oracle_rule_compiler_showcase();
    let report_b = run_oracle_rule_compiler_showcase();
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.digest_hex.len(), 16);

    let audit = &report_a.corpus_audit;
    assert_eq!(
        audit.compiled_cards + audit.partial_cards + audit.fallback_cards,
        audit.total_cards
    );
    assert_eq!(
        audit.compiled_clauses + audit.unsupported_clauses,
        audit.total_clauses
    );

    let json = run_oracle_rule_compiler_showcase_json().expect("showcase JSON serializes");
    let decoded: OracleRuleCompilerReport =
        serde_json::from_str(&json).expect("showcase JSON deserializes");
    assert_eq!(decoded, report_a);
}
