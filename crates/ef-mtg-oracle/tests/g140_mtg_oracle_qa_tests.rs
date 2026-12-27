#![forbid(unsafe_code)]

use ef_mtg_oracle::{
    ExtractedKeywordKind, MAX_HYBRID_PIPS, MAX_KEYWORD_PARAM, MAX_MANA_COST_BYTES,
    MAX_MANA_COST_TOKENS, MAX_ORACLE_BYTES, MAX_ORACLE_LINES, MAX_PHYREXIAN_PIPS,
    ManaCostBoundsError, ManaPipToken, ORACLE_AUDIT_KANI_HARNESS_COUNT,
    ORACLE_COST_TRIGGER_KANI_HARNESS_COUNT, OracleTextBoundsError, OracleTriggerClassification,
    OracleTriggerKind, ParsedManaCostSummary, check_oracle_text_limits_pure,
    classify_oracle_triggers_bounded, compile_oracle_text, extract_keywords_bounded,
    ingest_atomic_cards_json, is_valid_keyword_param_pure, parse_mana_cost_bounded,
    validate_oracle_text_bounds, wild_showcase_catalog,
};
use ef_mtg_rules::{Color, ColorIdentity};

#[test]
fn mana_cost_parser_edge_cases_caps_and_malformed_rejection() {
    assert_eq!(ORACLE_COST_TRIGGER_KANI_HARNESS_COUNT, 2);

    // Empty and whitespace-only costs yield zero mana value.
    for empty in ["", "   \t "] {
        let parsed = parse_mana_cost_bounded(empty).unwrap();
        assert!(parsed.tokens.is_empty());
        assert_eq!(parsed.mana_value, 0);
    }

    // Lowercase symbols normalize to uppercase tokens.
    let lower = parse_mana_cost_bounded(" {2} {w/u} {b/p} {x} {c} {s} ").unwrap();
    assert_eq!(lower.mana_value, 6);
    assert_eq!(lower.x_pips, 1);
    assert_eq!(lower.hybrid_pips, 1);
    assert_eq!(lower.phyrexian_pips, 1);
    assert!(matches!(lower.tokens[0], ManaPipToken::Generic(2)));
    assert!(matches!(
        lower.tokens[1],
        ManaPipToken::Hybrid {
            first: b'W',
            second: b'U'
        }
    ));
    assert!(matches!(lower.tokens[2], ManaPipToken::Phyrexian('B')));
    assert!(matches!(lower.tokens[3], ManaPipToken::VariableX));
    assert!(matches!(lower.tokens[4], ManaPipToken::Colored('C')));
    assert!(matches!(lower.tokens[5], ManaPipToken::Colored('S')));

    // JSON round-trip preserves exact summary.
    let json = serde_json::to_string(&lower).unwrap();
    let rt: ParsedManaCostSummary = serde_json::from_str(&json).unwrap();
    assert_eq!(rt, lower);
    assert!(json.is_ascii());

    // Hybrid and Phyrexian pip caps fail closed.
    assert!(matches!(
        parse_mana_cost_bounded(&"{W/U}".repeat(usize::from(MAX_HYBRID_PIPS) + 1)),
        Err(ManaCostBoundsError::HybridPipCapExceeded { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&"{B/P}".repeat(usize::from(MAX_PHYREXIAN_PIPS) + 1)),
        Err(ManaCostBoundsError::PhyrexianPipCapExceeded { .. })
    ));

    // Malformed pip tokens and unbalanced/nested braces fail closed.
    for bad in ["{}", "{Z}", "{W/W}", "{C/P}", "{1/W}", "{WU}"] {
        assert!(
            matches!(
                parse_mana_cost_bounded(bad),
                Err(ManaCostBoundsError::InvalidPipToken { .. })
            ),
            "expected InvalidPipToken for `{bad}`"
        );
    }
    for bad_brace in ["{{W}}", "{W", "W}", "2WW", "{W}{"] {
        assert!(
            matches!(
                parse_mana_cost_bounded(bad_brace),
                Err(ManaCostBoundsError::UnbalancedBraces)
            ),
            "expected UnbalancedBraces for `{bad_brace}`"
        );
    }

    // Error Display strings are strictly pure ASCII.
    for err in [
        ManaCostBoundsError::CostTooLong {
            bytes: MAX_MANA_COST_BYTES + 1,
            max: MAX_MANA_COST_BYTES,
        },
        ManaCostBoundsError::TooManyTokens {
            tokens: MAX_MANA_COST_TOKENS + 1,
            max: MAX_MANA_COST_TOKENS,
        },
        ManaCostBoundsError::UnbalancedBraces,
        ManaCostBoundsError::InvalidPipToken {
            token: "BAD".to_owned(),
        },
        ManaCostBoundsError::GenericOutOfRange { value: 120 },
    ] {
        assert!(err.to_string().is_ascii());
    }
}

#[test]
fn oracle_text_bounds_delimiters_bidi_and_parameterized_keywords() {
    assert_eq!(ORACLE_AUDIT_KANI_HARNESS_COUNT, 2);
    assert!(check_oracle_text_limits_pure(
        MAX_ORACLE_BYTES,
        MAX_ORACLE_LINES,
        32
    ));
    assert!(!check_oracle_text_limits_pure(MAX_ORACLE_BYTES + 1, 1, 0));
    assert!(!check_oracle_text_limits_pure(1, MAX_ORACLE_LINES + 1, 0));
    assert!(!check_oracle_text_limits_pure(1, 1, 33));
    assert!(is_valid_keyword_param_pure(MAX_KEYWORD_PARAM));
    assert!(!is_valid_keyword_param_pure(MAX_KEYWORD_PARAM + 1));

    // Byte and line ceilings.
    let at_byte_cap = "a".repeat(MAX_ORACLE_BYTES);
    assert!(validate_oracle_text_bounds(&at_byte_cap).is_ok());
    let over_byte_cap = "a".repeat(MAX_ORACLE_BYTES + 1);
    assert!(matches!(
        validate_oracle_text_bounds(&over_byte_cap),
        Err(OracleTextBoundsError::TextTooLarge { .. })
    ));
    let over_line_cap = "\n".repeat(MAX_ORACLE_LINES);
    assert!(matches!(
        validate_oracle_text_bounds(&over_line_cap),
        Err(OracleTextBoundsError::TooManyLines { .. })
    ));

    // Control char, bidi override, and mismatched delimiters fail closed.
    assert!(matches!(
        validate_oracle_text_bounds("bad\x07bell"),
        Err(OracleTextBoundsError::ForbiddenControlChar { .. })
    ));
    assert!(matches!(
        validate_oracle_text_bounds("bidi\u{202E}flip"),
        Err(OracleTextBoundsError::ForbiddenControlChar { .. })
    ));
    for bad in ["{W", "W}", "(a", "a)", "[x", "x]", "{(})"] {
        assert!(
            matches!(
                validate_oracle_text_bounds(bad),
                Err(OracleTextBoundsError::UnbalancedDelimiter { .. })
            ),
            "expected UnbalancedDelimiter for `{bad}`"
        );
    }

    // Reminder text ignored; parameterized keywords extracted and sorted.
    let text = "Flying (haste, menace)\nWard 3, Toxic 2, Annihilator 4, Crew 5\nFlying";
    let report = extract_keywords_bounded(text).unwrap();
    assert_eq!(report.bounds.line_count, 3);
    assert_eq!(
        report.keywords,
        vec![
            ExtractedKeywordKind::Annihilator { count: 4 },
            ExtractedKeywordKind::Crew { power: 5 },
            ExtractedKeywordKind::Flying,
            ExtractedKeywordKind::Toxic { value: 2 },
            ExtractedKeywordKind::Ward { cost: 3 },
        ]
    );
    assert!(matches!(
        extract_keywords_bounded("Ward 101"),
        Err(OracleTextBoundsError::ParameterOutOfBounds {
            keyword: "ward",
            value: 101,
            ..
        })
    ));
}

#[test]
fn trigger_classifier_ir_compiler_and_atomic_json_ingestion() {
    let over_text = "x".repeat(MAX_ORACLE_BYTES + 1);
    assert!(matches!(
        classify_oracle_triggers_bounded(&over_text),
        Err(ManaCostBoundsError::OracleTextTooLong { .. })
    ));

    let trig = classify_oracle_triggers_bounded(
        "When this creature enters the battlefield, draw a card. When ~ dies, gain 1 life.",
    )
    .unwrap();
    assert_eq!(
        trig.kinds,
        vec![OracleTriggerKind::Etb, OracleTriggerKind::Dies]
    );
    let trig_json = serde_json::to_string(&trig).unwrap();
    let trig_rt: OracleTriggerClassification = serde_json::from_str(&trig_json).unwrap();
    assert_eq!(trig_rt, trig);

    // IR compilation is deterministic across repeated calls.
    let oracle = "Flying\nWhen ~ enters the battlefield, draw a card.\n{T}: Add {U}.";
    let (ir_a, cov_a) = compile_oracle_text(oracle);
    let (ir_b, cov_b) = compile_oracle_text(oracle);
    assert_eq!(ir_a, ir_b);
    assert_eq!(cov_a, cov_b);
    assert_eq!(
        cov_a.total_clauses,
        cov_a.compiled_clauses + cov_a.fallback_clauses
    );

    // Malformed AtomicCards JSON fails closed.
    assert!(ingest_atomic_cards_json("{not valid json").is_err());

    // Color identity derivation from ingested MTGJSON AtomicCards subset.
    let sample_doc = r#"{
        "data": {
            "QA Hybrid Test": [
                {
                    "name": "QA Hybrid Test",
                    "manaCost": "{1}{W/U}{B/P}",
                    "type": "Creature - Wizard",
                    "text": "Flying\nWhen ~ enters, draw a card.",
                    "power": "2",
                    "toughness": "3",
                    "layout": "normal",
                    "colorIdentity": ["W", "U", "B"]
                }
            ]
        }
    }"#;
    let compiled = ingest_atomic_cards_json(sample_doc).unwrap();
    assert_eq!(compiled.len(), 1);
    let card = &compiled[0];
    let expected_ci = ColorIdentity::from_color(Color::White)
        .union(ColorIdentity::from_color(Color::Blue))
        .union(ColorIdentity::from_color(Color::Black));
    assert_eq!(card.card.color_identity, expected_ci);
}

#[test]
fn wild_showcase_catalog_determinism_and_coverage_conservation() {
    let cat_a = wild_showcase_catalog();
    let cat_b = wild_showcase_catalog();
    assert_eq!(cat_a.len(), 26);
    assert_eq!(cat_a, cat_b);

    for entry in &cat_a {
        assert!(!entry.card.name.trim().is_empty());
        let cov = &entry.metrics;
        assert_eq!(
            cov.total_clauses,
            cov.compiled_clauses + cov.fallback_clauses
        );
        assert!(cov.coverage_pct.is_finite());
        assert!((0.0..=100.0).contains(&cov.coverage_pct));
    }
}
