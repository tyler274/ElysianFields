#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    ABILITY_SYNTH_BOUNDS_KANI_HARNESS_COUNT, AbilitySynthBoundsError, AstBudgetState,
    CompilationGrade, DEFAULT_AST_NODE_BUDGET, DEFAULT_MAX_AST_DEPTH, KeywordAbility,
    MAX_AST_DEPTH, MAX_AST_NODE_BUDGET, MAX_SYNTH_MANA_VALUE, MIN_AST_DEPTH, MIN_AST_NODE_BUDGET,
    ManaCostPips, OracleAbilitySynthesizer, OracleCardInput, SynthesizerShowcaseSummary,
    clamp_ast_depth, clamp_ast_node_budget, clamp_max_ast_depth, compute_ir_digest,
    normalize_oracle_text, parse_single_keyword, showcase_oracle_ability_synthesizer,
    showcase_sample_cards, strip_reminder_text, synthesize_card_ir, validate_ast_step,
    validate_compiled_ir_node_budget, validate_mana_cost_synthesis,
};

#[test]
fn ast_depth_node_budget_and_mana_cost_bounds_fail_closed() {
    assert_eq!(ABILITY_SYNTH_BOUNDS_KANI_HARNESS_COUNT, 2);
    const {
        assert!(MIN_AST_DEPTH <= DEFAULT_MAX_AST_DEPTH);
        assert!(DEFAULT_MAX_AST_DEPTH <= MAX_AST_DEPTH);
        assert!(MIN_AST_NODE_BUDGET <= DEFAULT_AST_NODE_BUDGET);
        assert!(DEFAULT_AST_NODE_BUDGET <= MAX_AST_NODE_BUDGET);
    }

    assert_eq!(clamp_max_ast_depth(0), MIN_AST_DEPTH);
    assert_eq!(clamp_max_ast_depth(u32::MAX), MAX_AST_DEPTH);
    assert_eq!(clamp_ast_depth(999, 16), 16);
    assert_eq!(clamp_ast_node_budget(0), MIN_AST_NODE_BUDGET);
    assert_eq!(clamp_ast_node_budget(u64::MAX), MAX_AST_NODE_BUDGET);

    let s0 = AstBudgetState::new(2, 2);
    let s1 = s0.enter_node().expect("node 1");
    let s2 = s1.enter_node().expect("node 2");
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

    let pips = ManaCostPips {
        generic: 1,
        white: 1,
        blue: 2,
        ..ManaCostPips::default()
    };
    assert_eq!(pips.colored_pip_count_checked(), Ok(3));
    assert_eq!(validate_mana_cost_synthesis(pips, 10), Ok(4));
    assert_eq!(
        validate_mana_cost_synthesis(pips, 3),
        Err(AbilitySynthBoundsError::ManaValueExceeded {
            mana_value: 4,
            max_mana_value: 3,
        })
    );
    assert_eq!(
        validate_mana_cost_synthesis(
            ManaCostPips {
                green: u32::MAX,
                red: 1,
                ..ManaCostPips::default()
            },
            u32::MAX,
        ),
        Err(AbilitySynthBoundsError::ManaCostOverflow)
    );
    assert_eq!(
        validate_mana_cost_synthesis(
            ManaCostPips {
                generic: MAX_SYNTH_MANA_VALUE + 1,
                ..ManaCostPips::default()
            },
            u32::MAX,
        ),
        Err(AbilitySynthBoundsError::ManaValueExceeded {
            mana_value: MAX_SYNTH_MANA_VALUE + 1,
            max_mana_value: MAX_SYNTH_MANA_VALUE,
        })
    );

    let card = OracleCardInput::new(
        "Orbital Archivist",
        "Legendary Creature - Wizard",
        "Flying\nWhen Orbital Archivist enters the battlefield, draw a card.",
    )
    .with_mana_cost("{2}{U}")
    .with_pt("2", "3");
    let ir = synthesize_card_ir(&card);
    assert!(ir.is_commander_candidate);
    let node_count = validate_compiled_ir_node_budget(&ir, DEFAULT_AST_NODE_BUDGET)
        .expect("compiled IR fits default node budget");
    assert!(node_count >= 2);
}

#[test]
fn unsupported_clause_fallback_reminder_stripping_and_normalization() {
    let stripped = strip_reminder_text("Flying (This creature can't be blocked except by flyers.)");
    assert_eq!(stripped.trim(), "Flying");
    let normalized = normalize_oracle_text(
        "Astral Scout",
        "When Astral Scout enters the battlefield, draw a card.",
    );
    assert!(!normalized.is_empty());

    assert_eq!(parse_single_keyword("flying"), Some(KeywordAbility::Flying));
    assert_eq!(parse_single_keyword("completely_unknown_kw"), None);

    let full_card = OracleCardInput::new(
        "Full Card",
        "Creature - Bird",
        "Flying\nWhen Full Card enters the battlefield, draw a card.",
    );
    let full_ir = synthesize_card_ir(&full_card);
    assert_eq!(full_ir.grade, CompilationGrade::Full);
    assert!(full_ir.unsupported_clauses.is_empty());

    let partial_card = OracleCardInput::new(
        "Partial Card",
        "Creature - Construct",
        "Flying\nPerform an utterly unrecognized cosmic ritual involving imaginary bells.",
    );
    let partial_ir = synthesize_card_ir(&partial_card);
    assert_eq!(partial_ir.grade, CompilationGrade::Partial);
    assert!(!partial_ir.keywords.is_empty());
    assert!(!partial_ir.unsupported_clauses.is_empty());

    let fallback_card = OracleCardInput::new(
        "Fallback Card",
        "Artifact",
        "Perform an utterly unrecognized cosmic ritual involving imaginary bells.",
    );
    let fallback_ir = synthesize_card_ir(&fallback_card);
    assert_eq!(fallback_ir.grade, CompilationGrade::Fallback);
    assert!(!fallback_ir.unsupported_clauses.is_empty());
}

#[test]
fn synthesizer_batch_determinism_digest_and_showcase_roundtrip() {
    let synth = OracleAbilitySynthesizer::new();
    let sample = showcase_sample_cards();
    assert!(!sample.is_empty());

    let report_a = synth.synthesize_batch(&sample);
    let report_b = synth.synthesize_batch(&sample);
    assert_eq!(report_a, report_b);

    let first_ir = synth.synthesize(&sample[0]);
    assert_eq!(compute_ir_digest(&first_ir), first_ir.ir_digest);
    assert_ne!(first_ir.ir_digest, 0);

    let mutated = OracleCardInput::new(
        "Different Card Name",
        &sample[0].type_line,
        &sample[0].oracle_text,
    );
    assert_ne!(synth.synthesize(&mutated).ir_digest, first_ir.ir_digest);

    let sc_a = showcase_oracle_ability_synthesizer();
    let sc_b = showcase_oracle_ability_synthesizer();
    assert_eq!(sc_a, sc_b);

    let json = serde_json::to_string(&sc_a).expect("serialize showcase");
    assert!(json.is_ascii());
    let restored: SynthesizerShowcaseSummary =
        serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(restored, sc_a);
}
