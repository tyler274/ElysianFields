//! Extended QA tests for `ef-card-search-filter` covering query bounds,
//! 5-bit WUBRG color-identity subset soundness, malformed query errors, and
//! deterministic sorted result digests.

#![forbid(unsafe_code)]

use ef_card_search_filter::{
    MAX_QUERY_BYTES, MAX_QUERY_NESTING_DEPTH, MAX_QUERY_TOKENS, QueryBoundsError, SortOrder,
    WUBRG_MASK_ALL, card_matches_commander_ci_checked, compute_sorted_result_digest_hex,
    is_valid_ci_mask, parse_query, parse_wubrg_ci_mask, sample_catalog, search_cards,
    validate_query_bounds,
};

#[test]
fn query_bounds_reject_oversize_deep_nesting_unbalanced_and_unterminated() {
    let long = "a".repeat(MAX_QUERY_BYTES + 1);
    assert!(matches!(
        validate_query_bounds(&long),
        Err(QueryBoundsError::QueryTooLong { .. })
    ));

    let deep = format!(
        "{}x{}",
        "(".repeat(MAX_QUERY_NESTING_DEPTH + 1),
        ")".repeat(MAX_QUERY_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_query_bounds(&deep),
        Err(QueryBoundsError::NestingTooDeep { .. })
    ));

    let many_tokens = "a ".repeat(MAX_QUERY_TOKENS + 1);
    assert!(matches!(
        validate_query_bounds(&many_tokens),
        Err(QueryBoundsError::TooManyTokens { .. })
    ));

    assert!(matches!(
        validate_query_bounds("c:u)"),
        Err(QueryBoundsError::UnbalancedParenClose)
    ));
    assert!(matches!(
        validate_query_bounds("(c:u"),
        Err(QueryBoundsError::UnbalancedParenOpen { unclosed: 1 })
    ));
    assert!(matches!(
        validate_query_bounds("o:\"draw a card"),
        Err(QueryBoundsError::UnterminatedQuote)
    ));

    assert!(parse_query("((c:u)").is_err());
    assert!(parse_query("o:\"unterminated").is_err());
}

#[test]
fn color_identity_mask_validation_and_search_determinism_hold() {
    assert!(is_valid_ci_mask(0));
    assert!(is_valid_ci_mask(WUBRG_MASK_ALL));
    assert!(!is_valid_ci_mask(WUBRG_MASK_ALL + 1));

    let wu = parse_wubrg_ci_mask("WU").expect("valid WU mask");
    let wub = parse_wubrg_ci_mask("WUB").expect("valid WUB mask");
    assert_eq!(card_matches_commander_ci_checked(wub, wu), Ok(true));
    assert_eq!(card_matches_commander_ci_checked(wu, wub), Ok(false));
    assert!(card_matches_commander_ci_checked(0x20, wub).is_err());

    let catalog = sample_catalog();
    let res_a = search_cards(&catalog, "mv<=4", SortOrder::ManaValueAsc).expect("search A");
    let res_b = search_cards(&catalog, "mv<=4", SortOrder::ManaValueAsc).expect("search B");
    assert_eq!(res_a.matched_ids, res_b.matched_ids);
    let ids_a: Vec<&str> = res_a.matched_ids.iter().map(String::as_str).collect();
    let ids_b: Vec<&str> = res_b.matched_ids.iter().map(String::as_str).collect();
    assert_eq!(
        compute_sorted_result_digest_hex(&ids_a),
        compute_sorted_result_digest_hex(&ids_b)
    );

    let mut reversed = ids_a.clone();
    reversed.reverse();
    assert_eq!(
        compute_sorted_result_digest_hex(&ids_a),
        compute_sorted_result_digest_hex(&reversed)
    );
}
