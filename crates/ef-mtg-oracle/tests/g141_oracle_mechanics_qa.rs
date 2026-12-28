//! Extended QA tests for `ef-mtg-oracle` covering malformed/empty/huge Oracle text,
//! reminder stripping/delimiter guards, hybrid/Phyrexian/X mana parsing, trigger
//! classification edge cases, and determinism.

#![forbid(unsafe_code)]

use ef_mtg_oracle::{
    CoverageMetrics, ExtractedKeywordKind, MAX_GENERIC_PIP_VALUE, MAX_HYBRID_PIPS,
    MAX_KEYWORD_PARAM, MAX_MANA_COST_BYTES, MAX_MANA_COST_TOKENS, MAX_ORACLE_BYTES,
    MAX_ORACLE_LINES, MAX_PHYREXIAN_PIPS, MAX_X_PIPS, ManaCostBoundsError, OracleIr,
    OracleTextBoundsError, OracleTriggerKind, classify_oracle_triggers_bounded,
    compile_oracle_text, extract_keywords_bounded, ingest_atomic_cards_json,
    parse_mana_cost_bounded, validate_oracle_text_bounds,
};

#[test]
fn empty_huge_control_and_unbalanced_oracle_text_fail_closed() {
    let (empty_ir, empty_metrics) = compile_oracle_text("");
    assert!(empty_ir.is_empty());
    assert_eq!(empty_metrics, CoverageMetrics::from_ir(&empty_ir));
    assert_eq!(empty_metrics.total_clauses, 0);
    assert_eq!(empty_metrics.coverage_pct, 100.0);

    let ok_empty = validate_oracle_text_bounds("").expect("empty text within bounds");
    assert_eq!(ok_empty.byte_len, 0);
    assert_eq!(ok_empty.line_count, 0);
    assert_eq!(ok_empty.symbol_count, 0);

    let oversized = "a".repeat(MAX_ORACLE_BYTES + 1);
    assert!(matches!(
        validate_oracle_text_bounds(&oversized),
        Err(OracleTextBoundsError::TextTooLarge { actual, max_allowed })
            if actual == MAX_ORACLE_BYTES + 1 && max_allowed == MAX_ORACLE_BYTES
    ));

    let too_many_lines = "Flying\n".repeat(MAX_ORACLE_LINES + 1);
    assert!(matches!(
        validate_oracle_text_bounds(&too_many_lines),
        Err(OracleTextBoundsError::TooManyLines { actual, max_allowed })
            if actual == MAX_ORACLE_LINES + 1 && max_allowed == MAX_ORACLE_LINES
    ));

    let bidi = "Flying \u{202E}deathtouch";
    assert!(matches!(
        validate_oracle_text_bounds(bidi),
        Err(OracleTextBoundsError::ForbiddenControlChar {
            codepoint: 0x202E,
            ..
        })
    ));

    assert!(matches!(
        validate_oracle_text_bounds("Draw a card (unclosed reminder"),
        Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: '(' })
    ));
    assert!(matches!(
        validate_oracle_text_bounds("Pay {W(U})."),
        Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: '}' })
    ));
}

#[test]
fn keyword_reminder_and_parameter_bounds_are_deterministic() {
    let text = "Flying, vigilance\nWard 2 (Whenever this creature becomes the target of a spell or ability an opponent controls, counter it unless that player pays {2}.)\nToxic 3\nCrew 4";
    let report_a = extract_keywords_bounded(text).expect("valid keyword block");
    let report_b = extract_keywords_bounded(text).expect("deterministic repeat");
    assert_eq!(report_a, report_b);
    assert!(report_a.keywords.contains(&ExtractedKeywordKind::Flying));
    assert!(report_a.keywords.contains(&ExtractedKeywordKind::Vigilance));
    assert!(
        report_a
            .keywords
            .contains(&ExtractedKeywordKind::Ward { cost: 2 })
    );
    assert!(
        report_a
            .keywords
            .contains(&ExtractedKeywordKind::Toxic { value: 3 })
    );
    assert!(
        report_a
            .keywords
            .contains(&ExtractedKeywordKind::Crew { power: 4 })
    );

    let bad_ward = format!("Ward {}", MAX_KEYWORD_PARAM + 1);
    assert!(matches!(
        extract_keywords_bounded(&bad_ward),
        Err(OracleTextBoundsError::ParameterOutOfBounds {
            keyword: "ward",
            ..
        })
    ));

    let (compiled_a, metrics_a) = compile_oracle_text(text);
    let (compiled_b, metrics_b) = compile_oracle_text(text);
    assert_eq!(compiled_a, compiled_b);
    assert_eq!(metrics_a, metrics_b);
    assert!(!compiled_a.is_empty());
}

#[test]
fn hybrid_phyrexian_and_x_mana_parsing_enforces_exact_caps() {
    let mixed = parse_mana_cost_bounded("{X}{2}{W/U}{B/P}{2/G}").expect("mixed cost parses");
    assert_eq!(mixed.x_pips, 1);
    assert_eq!(mixed.hybrid_pips, 2);
    assert_eq!(mixed.phyrexian_pips, 1);
    assert_eq!(mixed.tokens.len(), 5);
    assert_eq!(mixed.mana_value, 6);

    assert!(
        parse_mana_cost_bounded("")
            .expect("empty cost")
            .tokens
            .is_empty()
    );
    assert!(matches!(
        parse_mana_cost_bounded(&"{W}".repeat(MAX_MANA_COST_TOKENS + 1)),
        Err(ManaCostBoundsError::TooManyTokens { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&format!("{{{}}}", "1".repeat(MAX_MANA_COST_BYTES))),
        Err(ManaCostBoundsError::CostTooLong { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&format!("{{{}}}", MAX_GENERIC_PIP_VALUE + 1)),
        Err(ManaCostBoundsError::GenericOutOfRange { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&"{X}".repeat(usize::from(MAX_X_PIPS) + 1)),
        Err(ManaCostBoundsError::XPipCapExceeded { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&"{W/U}".repeat(usize::from(MAX_HYBRID_PIPS) + 1)),
        Err(ManaCostBoundsError::HybridPipCapExceeded { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&"{B/P}".repeat(usize::from(MAX_PHYREXIAN_PIPS) + 1)),
        Err(ManaCostBoundsError::PhyrexianPipCapExceeded { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded("{W}{U"),
        Err(ManaCostBoundsError::UnbalancedBraces)
    ));
    assert!(matches!(
        parse_mana_cost_bounded("{Q/Z}"),
        Err(ManaCostBoundsError::InvalidPipToken { .. })
    ));
}

#[test]
fn trigger_classification_and_atomic_cards_ingest_handle_edge_cases() {
    let oracle = concat!(
        "When this creature enters the battlefield, draw a card.\n",
        "Whenever this creature dies, each opponent loses 1 life.\n",
        "Whenever this creature attacks, create a 1/1 token.\n",
        "At the beginning of your upkeep, scry 1.\n",
        "At the beginning of your end step, untap target land.\n",
        "Whenever you cast a spell, gain 1 life.\n",
    );
    let cls = classify_oracle_triggers_bounded(oracle).expect("trigger classification");
    assert!(cls.kinds.contains(&OracleTriggerKind::Etb));
    assert!(cls.kinds.contains(&OracleTriggerKind::Dies));
    assert!(cls.kinds.contains(&OracleTriggerKind::Attack));
    assert!(cls.kinds.contains(&OracleTriggerKind::Upkeep));
    assert!(cls.kinds.contains(&OracleTriggerKind::EndStep));
    assert!(cls.kinds.contains(&OracleTriggerKind::Cast));

    let (ir, _) = compile_oracle_text(oracle);
    assert!(
        ir.iter()
            .all(|clause| matches!(clause, OracleIr::TriggeredAbility { .. }))
    );

    let oversized = "When it dies, draw.\n".repeat(MAX_ORACLE_BYTES);
    assert!(matches!(
        classify_oracle_triggers_bounded(&oversized),
        Err(ManaCostBoundsError::OracleTextTooLong { .. })
    ));

    let bad_json = "{ not valid json";
    assert!(ingest_atomic_cards_json(bad_json).is_err());
}
