//! G144.18 QA suite for `ef-card-search-filter`.
//!
//! Verifies panic-freedom, recursion-depth caps, non-ASCII / RLO rejection, and
//! deterministic result digests across hostile and deeply nested queries.

#![forbid(unsafe_code)]

use ef_card_search_filter::parser::MAX_PARSER_RECURSION_DEPTH;
use ef_card_search_filter::{
    ArenaQueryError, MAX_QUERY_BYTES, MAX_QUERY_NESTING_DEPTH, QueryBoundsError,
    evaluate_arena_query, parse_arena_query, parse_query, sample_catalog, validate_query_bounds,
};

#[test]
fn search_parsers_reject_deep_nesting_oversize_and_bidi_without_panicking() {
    let deep_parens = format!(
        "{}a{}",
        "(".repeat(MAX_PARSER_RECURSION_DEPTH + 4),
        ")".repeat(MAX_PARSER_RECURSION_DEPTH + 4)
    );
    assert!(parse_query(&deep_parens).is_err());

    let deep_minus = format!("{}a", "-".repeat(MAX_PARSER_RECURSION_DEPTH + 4));
    assert!(parse_query(&deep_minus).is_err());

    let deep_bounds = format!(
        "{}a{}",
        "(".repeat(MAX_QUERY_NESTING_DEPTH + 1),
        ")".repeat(MAX_QUERY_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_query_bounds(&deep_bounds),
        Err(QueryBoundsError::NestingTooDeep { .. })
    ));

    let oversized = "a".repeat(MAX_QUERY_BYTES + 1);
    assert!(matches!(
        validate_query_bounds(&oversized),
        Err(QueryBoundsError::QueryTooLong { .. })
    ));

    for hostile in [
        "o:\u{202E}evil",
        "o:\u{00AD}soft",
        "o:\u{2060}join",
        "o:\u{200B}zwsp",
        "t:\u{FEFF}bom",
    ] {
        assert_eq!(
            parse_arena_query(hostile),
            Err(ArenaQueryError::NonAsciiInput)
        );
    }

    for malformed in ["", "   ", "((", "))", "\"\\", "id<=zz", "t:a AND", "OR t:b"] {
        let _ = parse_query(malformed);
        let _ = parse_arena_query(malformed);
    }
}

#[test]
fn arena_query_results_and_digests_are_stable_across_repeated_runs() {
    let catalog = sample_catalog();
    let r1 = evaluate_arena_query(&catalog, "f:commander id<=wubrg mv<=6").expect("r1");
    let r2 = evaluate_arena_query(&catalog, "f:commander id<=wubrg mv<=6").expect("r2");
    assert_eq!(r1.result_digest_hex, r2.result_digest_hex);
    assert_eq!(r1.matched_card_ids, r2.matched_card_ids);
}
