//! Integration tests for Scryfall/Commander query parser bounds, 5-bit WUBRG
//! color-identity filter soundness, and order-independent result digests.

use ef_card_search_filter::{
    MAX_QUERY_BYTES, MAX_QUERY_NESTING_DEPTH, MAX_QUERY_TOKENS, QueryBoundsError,
    card_matches_commander_ci_checked, check_query_limits_pure, compute_sorted_result_digest_hex,
    parse_wubrg_ci_mask, validate_query_bounds,
};

#[test]
fn query_bounds_accept_valid_and_reject_malformed_or_excessive() {
    let ok = validate_query_bounds("(t:creature or t:artifact) id<=ug mv<=3 o:\"draw a card\"")
        .expect("valid query");
    assert_eq!(ok.max_depth, 1);
    assert!(check_query_limits_pure(
        ok.byte_len,
        ok.token_count,
        ok.max_depth
    ));

    assert!(matches!(
        validate_query_bounds(&"a".repeat(MAX_QUERY_BYTES + 1)),
        Err(QueryBoundsError::QueryTooLong { .. })
    ));
    let many_tokens = vec!["x"; MAX_QUERY_TOKENS + 1].join(" ");
    assert!(matches!(
        validate_query_bounds(&many_tokens),
        Err(QueryBoundsError::TooManyTokens { .. })
    ));
    let deep = format!(
        "{}a{}",
        "(".repeat(MAX_QUERY_NESTING_DEPTH + 1),
        ")".repeat(MAX_QUERY_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_query_bounds(&deep),
        Err(QueryBoundsError::NestingTooDeep { .. })
    ));
    assert_eq!(
        validate_query_bounds("t:land)"),
        Err(QueryBoundsError::UnbalancedParenClose)
    );
    assert_eq!(
        validate_query_bounds("((t:land)"),
        Err(QueryBoundsError::UnbalancedParenOpen { unclosed: 1 })
    );
    assert_eq!(
        validate_query_bounds("o:\"unterminated"),
        Err(QueryBoundsError::UnterminatedQuote)
    );
}

#[test]
fn wubrg_ci_soundness_and_order_independent_result_digest() {
    assert_eq!(parse_wubrg_ci_mask("c"), Some(0));
    assert_eq!(parse_wubrg_ci_mask("UG"), Some(0b10010));
    assert_eq!(parse_wubrg_ci_mask("invalid"), None);

    let ug = parse_wubrg_ci_mask("ug").expect("ug");
    assert_eq!(card_matches_commander_ci_checked(ug, 0), Ok(true));
    assert_eq!(card_matches_commander_ci_checked(ug, 0b00010), Ok(true));
    assert_eq!(card_matches_commander_ci_checked(ug, 0b01000), Ok(false));
    assert_eq!(
        card_matches_commander_ci_checked(0b10_0000, 0),
        Err(0b10_0000)
    );
    assert_eq!(
        card_matches_commander_ci_checked(ug, 0b100_0000),
        Err(0b100_0000)
    );

    let d1 = compute_sorted_result_digest_hex(&["card_b", "card_a", "card_c", "card_a"]);
    let d2 = compute_sorted_result_digest_hex(&["card_c", "card_b", "card_a"]);
    assert_eq!(d1, d2);
    assert_eq!(d1.len(), 16);
}
