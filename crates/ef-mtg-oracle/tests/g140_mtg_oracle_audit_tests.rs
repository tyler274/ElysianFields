#![forbid(unsafe_code)]

//! Regression tests for G140.489 `ef-mtg-oracle` audit hardening:
//! JSON payload cap on `ingest_atomic_cards_json`, Unicode modal/bullet/Saga/loyalty
//! parsing after pure-ASCII escaping, deeply nested parens, and bounded mana/keyword guards.

use ef_mtg_oracle::{
    ExtractedKeywordKind, MAX_ATOMIC_CARDS_JSON_BYTES, MAX_GENERIC_PIP_VALUE, MAX_HYBRID_PIPS,
    MAX_KEYWORD_PARAM, MAX_MANA_COST_BYTES, MAX_MANA_COST_TOKENS, MAX_PHYREXIAN_PIPS, MAX_X_PIPS,
    ManaCostBoundsError, OracleError, OracleIr, OracleTextBoundsError, compile_oracle_text,
    extract_keywords_bounded, ingest_atomic_cards_json, parse_mana_cost_bounded,
    validate_oracle_text_bounds, wild_showcase_catalog,
};

#[test]
fn ingest_atomic_cards_json_rejects_oversized_payload_before_parsing() {
    let oversized = " ".repeat(MAX_ATOMIC_CARDS_JSON_BYTES + 1);
    let err = match ingest_atomic_cards_json(&oversized) {
        Ok(_) => panic!("oversized AtomicCards JSON must fail closed"),
        Err(err) => err,
    };
    assert!(matches!(
        err,
        OracleError::PayloadTooLarge {
            bytes,
            max,
        } if bytes == MAX_ATOMIC_CARDS_JSON_BYTES + 1 && max == MAX_ATOMIC_CARDS_JSON_BYTES
    ));
}

#[test]
fn compile_oracle_text_preserves_unicode_modal_saga_loyalty_and_nested_parens() {
    let modal = "Choose one \u{2014}\n\u{2022} Draw a card.\n\u{2022} Destroy target artifact.";
    let (ir, metrics) = compile_oracle_text(modal);
    assert_eq!(
        ir,
        vec![OracleIr::ModalSpec {
            options: vec![
                "Draw a card.".to_owned(),
                "Destroy target artifact.".to_owned(),
            ],
        }]
    );
    assert_eq!(metrics.fallback_clauses, 0);

    let saga = "I \u{2014} Scry 2.\n\u{2212}3: Exile target creature.";
    let (saga_ir, _) = compile_oracle_text(saga);
    assert!(matches!(
        &saga_ir[0],
        OracleIr::TriggeredAbility { trigger, effect }
            if trigger == "Chapter I" && effect == "Scry 2."
    ));
    assert!(matches!(
        &saga_ir[1],
        OracleIr::ActivatedAbility { cost, effect }
            if cost == "\u{2212}3" && effect == "Exile target creature."
    ));

    // Keyword matching handles trailing spaces and stays safe on empty/nested parens.
    let (kw_ir, _) = compile_oracle_text("Flying, ward 2, reach (reminder ((nested)))");
    assert!(matches!(&kw_ir[0], OracleIr::KeywordAction(_)));

    // Unbalanced extra closing parens must never underflow depth.
    let (unbal_ir, _) = compile_oracle_text(")))Draw a card.");
    assert_eq!(unbal_ir.len(), 1);

    // Showcase catalog retains exact runtime Unicode dashes and minus signs.
    let catalog = wild_showcase_catalog();
    assert_eq!(catalog.len(), 26);
    assert!(catalog.iter().any(|c| {
        c.card
            .faces
            .iter()
            .any(|f| f.type_line.contains('\u{2014}'))
    }));
    assert!(catalog.iter().any(|c| {
        c.card
            .faces
            .iter()
            .any(|f| f.oracle_text.contains('\u{2212}'))
    }));
}

#[test]
fn bounded_mana_cost_and_oracle_keyword_parsers_enforce_all_caps() {
    assert!(matches!(
        parse_mana_cost_bounded(&"{1}".repeat((MAX_MANA_COST_BYTES / 3) + 1)),
        Err(ManaCostBoundsError::CostTooLong { .. })
    ));
    assert!(matches!(
        parse_mana_cost_bounded(&"{W}".repeat(MAX_MANA_COST_TOKENS + 1)),
        Err(ManaCostBoundsError::TooManyTokens { .. })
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
    assert_eq!(
        parse_mana_cost_bounded("{W{U}}"),
        Err(ManaCostBoundsError::UnbalancedBraces)
    );

    // BiDi override and unbalanced delimiters rejected safely on multi-byte UTF-8.
    assert!(matches!(
        validate_oracle_text_bounds("card \u{2014} text \u{202E} spoofing"),
        Err(OracleTextBoundsError::ForbiddenControlChar { .. })
    ));
    assert_eq!(
        validate_oracle_text_bounds("({)}"),
        Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: ')' })
    );
    assert!(matches!(
        extract_keywords_bounded(&format!("Ward {}", MAX_KEYWORD_PARAM + 1)),
        Err(OracleTextBoundsError::ParameterOutOfBounds {
            keyword: "ward",
            ..
        })
    ));
    let report = match extract_keywords_bounded("Flying, ward 2 (reminder text \u{2014} ignored)") {
        Ok(r) => r,
        Err(e) => panic!("expected valid keyword report, got {e}"),
    };
    assert_eq!(
        report.keywords,
        vec![
            ExtractedKeywordKind::Flying,
            ExtractedKeywordKind::Ward { cost: 2 },
        ]
    );
}
