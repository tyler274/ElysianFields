#![forbid(unsafe_code)]
//! Regression tests for `ef-card-search-filter` recursion guards, UTF-8 safety,
//! Arena clause bounds, and pure-ASCII diagnostics.

use ef_card_search_filter::{
    ArenaQueryError, ColorSet, QuerySpan, QuerySyntaxErrorKind, SearchCard, parse_arena_query,
    parse_query, parser::MAX_PARSER_RECURSION_DEPTH, safe_snippet,
};

#[test]
fn parse_query_rejects_deep_parens_and_unary_minus_without_stack_overflow() {
    let deep_parens = format!(
        "{}bolt{}",
        "(".repeat(MAX_PARSER_RECURSION_DEPTH + 10),
        ")".repeat(MAX_PARSER_RECURSION_DEPTH + 10)
    );
    let err = parse_query(&deep_parens).expect_err("deep parens must fail closed");
    assert_eq!(
        err.kind,
        QuerySyntaxErrorKind::UnexpectedToken {
            token: "<max depth exceeded>".to_owned(),
        }
    );

    let deep_not = format!("{}bolt", "-".repeat(MAX_PARSER_RECURSION_DEPTH + 10));
    let err = parse_query(&deep_not).expect_err("deep unary minus must fail closed");
    assert_eq!(
        err.kind,
        QuerySyntaxErrorKind::UnexpectedToken {
            token: "<max depth exceeded>".to_owned(),
        }
    );

    // Sequential (non-nested) unary negations beyond the depth cap must still parse.
    let seq = vec!["-x"; MAX_PARSER_RECURSION_DEPTH + 10].join(" ");
    assert!(parse_query(&seq).is_ok());

    // Exact maximum nesting depth succeeds.
    let exact_parens = format!(
        "{}bolt{}",
        "(".repeat(MAX_PARSER_RECURSION_DEPTH),
        ")".repeat(MAX_PARSER_RECURSION_DEPTH)
    );
    assert!(parse_query(&exact_parens).is_ok());
}

#[test]
fn type_line_parses_unicode_dashes_and_safe_snippet_handles_mid_char_spans() {
    let em = SearchCard::new(
        "u1",
        "Test Em",
        "{1}{U}",
        2,
        ColorSet::BLUE,
        "Legendary Creature \u{2014} Human Wizard",
    );
    assert!(em.is_legendary());
    assert!(em.has_subtype("Wizard"));

    let en = SearchCard::new(
        "u2",
        "Test En",
        "{2}{R}",
        3,
        ColorSet::RED,
        "Enchantment \u{2013} Saga",
    );
    assert!(en.is_saga());

    // Slice inside multi-byte UTF-8 character must expand to valid char boundaries.
    let utf8_query = "o:\"\u{2605}\u{2606}\"";
    let snippet = safe_snippet(utf8_query, QuerySpan::new(4, 5));
    assert_eq!(snippet, "\u{2605}");
}

#[test]
fn arena_query_reports_accurate_le_operator_tag_and_rejects_non_ascii() {
    let err = parse_arena_query("c<=r").expect_err("unsupported operator must fail closed");
    assert_eq!(
        err,
        ArenaQueryError::UnsupportedOperator {
            operator: "c<=".to_owned(),
        }
    );

    let err = parse_arena_query("o:\u{2014}").expect_err("non-ASCII must be rejected");
    assert_eq!(err, ArenaQueryError::NonAsciiInput);
}
