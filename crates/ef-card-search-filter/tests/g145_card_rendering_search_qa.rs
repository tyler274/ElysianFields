#![forbid(unsafe_code)]

use ef_card_search_filter::parser::MAX_PARSER_RECURSION_DEPTH;
use ef_card_search_filter::{
    ArenaQueryError, MAX_ARENA_CLAUSE_VALUE_BYTES, MAX_ARENA_QUERY_CLAUSES, MAX_QUERY_BYTES,
    MAX_QUERY_NESTING_DEPTH, QueryBoundsError, evaluate_arena_query, parse_arena_query,
    parse_query, sample_catalog, validate_query_bounds,
};

#[test]
fn arena_query_rejects_ascii_control_chars_and_non_ascii_bidi() {
    for hostile in [
        "o:draw\x00card",
        "t:artifact\x07",
        "o:flying\x1b",
        "t:creature\x7f",
    ] {
        assert_eq!(
            parse_arena_query(hostile),
            Err(ArenaQueryError::ControlCharInput),
            "expected ControlCharInput for `{hostile:?}`"
        );
    }

    for bidi in ["o:\u{202E}draw", "t:\u{200B}land", "o:\u{FEFF}tap"] {
        assert_eq!(parse_arena_query(bidi), Err(ArenaQueryError::NonAsciiInput));
    }

    // Standard ASCII whitespace tabs/newlines remain accepted.
    assert!(parse_arena_query("f:commander\tid<=wu\nmv<=4").is_ok());
}

#[test]
fn query_caps_and_parser_recursion_depth_fail_closed() {
    let too_many_clauses = (0..=MAX_ARENA_QUERY_CLAUSES)
        .map(|_| "t:a")
        .collect::<Vec<_>>()
        .join(" ");
    assert!(matches!(
        parse_arena_query(&too_many_clauses),
        Err(ArenaQueryError::TooManyClauses { .. })
    ));

    let long_val = format!("o:{}", "x".repeat(MAX_ARENA_CLAUSE_VALUE_BYTES + 1));
    assert!(matches!(
        parse_arena_query(&long_val),
        Err(ArenaQueryError::ClauseValueTooLong { .. })
    ));

    let over_bytes = "a".repeat(MAX_QUERY_BYTES + 1);
    assert!(matches!(
        validate_query_bounds(&over_bytes),
        Err(QueryBoundsError::QueryTooLong { .. })
    ));

    let deep_bounds = format!(
        "{}a{}",
        "(".repeat(MAX_QUERY_NESTING_DEPTH + 1),
        ")".repeat(MAX_QUERY_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_query_bounds(&deep_bounds),
        Err(QueryBoundsError::NestingTooDeep { .. })
    ));

    let deep_parser = format!(
        "{}a{}",
        "(".repeat(MAX_PARSER_RECURSION_DEPTH + 2),
        ")".repeat(MAX_PARSER_RECURSION_DEPTH + 2)
    );
    assert!(parse_query(&deep_parser).is_err());
}

#[test]
fn arena_query_results_and_digests_are_deterministic() {
    let catalog = sample_catalog();
    let r1 = evaluate_arena_query(&catalog, "f:commander id<=wubrg mv<=6").expect("r1");
    let r2 = evaluate_arena_query(&catalog, "f:commander id<=wubrg mv<=6").expect("r2");
    assert_eq!(r1.result_digest_hex, r2.result_digest_hex);
    assert_eq!(r1.matched_card_ids, r2.matched_card_ids);
}
