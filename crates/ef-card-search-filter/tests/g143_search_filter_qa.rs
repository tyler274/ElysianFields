//! G143.7 QA suite for `ef-card-search-filter`.
//!
//! Covers Scryfall/Commander query byte/token/nesting bounds, balanced parens
//! and quote closure, 5-bit WUBRG color-identity soundness, and deterministic
//! order-independent result digests.

#![forbid(unsafe_code)]

use ef_card_search_filter::{
    ColorSet, MAX_QUERY_BYTES, MAX_QUERY_NESTING_DEPTH, MAX_QUERY_TOKENS, QueryBoundsError,
    SortOrder, WUBRG_MASK_ALL, card_matches_commander_ci_checked, check_query_limits_pure,
    compute_sorted_result_digest_hex, is_valid_ci_mask, parse_arena_query, parse_wubrg_ci_mask,
    sample_catalog, search_cards, validate_query_bounds,
};

#[test]
fn query_bounds_reject_overflow_unbalanced_parens_and_unterminated_quotes() {
    assert!(check_query_limits_pure(
        MAX_QUERY_BYTES,
        MAX_QUERY_TOKENS,
        MAX_QUERY_NESTING_DEPTH
    ));
    assert!(!check_query_limits_pure(MAX_QUERY_BYTES + 1, 0, 0));
    assert!(!check_query_limits_pure(0, MAX_QUERY_TOKENS + 1, 0));
    assert!(!check_query_limits_pure(0, 0, MAX_QUERY_NESTING_DEPTH + 1));

    let too_long = "a".repeat(MAX_QUERY_BYTES + 1);
    assert!(matches!(
        validate_query_bounds(&too_long),
        Err(QueryBoundsError::QueryTooLong { .. })
    ));

    let too_many_tokens = vec!["x"; MAX_QUERY_TOKENS + 1].join(" ");
    assert!(matches!(
        validate_query_bounds(&too_many_tokens),
        Err(QueryBoundsError::TooManyTokens { .. })
    ));

    let too_deep = format!(
        "{}a{}",
        "(".repeat(MAX_QUERY_NESTING_DEPTH + 1),
        ")".repeat(MAX_QUERY_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_query_bounds(&too_deep),
        Err(QueryBoundsError::NestingTooDeep { .. })
    ));

    assert_eq!(
        validate_query_bounds("t:creature)"),
        Err(QueryBoundsError::UnbalancedParenClose)
    );
    assert_eq!(
        validate_query_bounds("((t:creature)"),
        Err(QueryBoundsError::UnbalancedParenOpen { unclosed: 1 })
    );
    assert_eq!(
        validate_query_bounds("o:\"draw a card"),
        Err(QueryBoundsError::UnterminatedQuote)
    );

    let ok = validate_query_bounds("(t:creature or t:instant) o:\"draw \\\"two\\\"\"")
        .expect("valid query");
    assert!(ok.max_depth == 1);
    assert!(ok.token_count > 0);
}

#[test]
fn wubrg_ci_masks_and_sorted_result_digests_are_sound_and_deterministic() {
    assert!(is_valid_ci_mask(0));
    assert!(is_valid_ci_mask(WUBRG_MASK_ALL));
    assert!(!is_valid_ci_mask(WUBRG_MASK_ALL + 1));

    assert_eq!(parse_wubrg_ci_mask("c"), Some(0));
    assert_eq!(parse_wubrg_ci_mask("wubrg"), Some(WUBRG_MASK_ALL));
    assert!(parse_wubrg_ci_mask("wu").is_some());
    assert!(parse_wubrg_ci_mask("invalid").is_none());

    // A WU card matches WUBRG commander, fails mono-W commander, and invalid masks fail closed.
    let wu = ColorSet::WHITE.bits() | ColorSet::BLUE.bits();
    let w_only = ColorSet::WHITE.bits();
    assert_eq!(
        card_matches_commander_ci_checked(WUBRG_MASK_ALL, wu),
        Ok(true)
    );
    assert_eq!(card_matches_commander_ci_checked(w_only, wu), Ok(false));
    assert!(card_matches_commander_ci_checked(WUBRG_MASK_ALL, 0b10_0000).is_err());

    // Arena query rejects empty and non-ASCII cleanly.
    assert!(parse_arena_query("mv<=3 id<=wu").is_ok());
    assert!(parse_arena_query("o:\u{2014}").is_err());

    // Order-independent digest equality.
    let d1 = compute_sorted_result_digest_hex(&["c3", "a1", "b2", "a1"]);
    let d2 = compute_sorted_result_digest_hex(&["b2", "c3", "a1"]);
    let d3 = compute_sorted_result_digest_hex(&["b2", "c3"]);
    assert_eq!(d1, d2);
    assert_ne!(d1, d3);

    let cat = sample_catalog();
    let r1 = search_cards(&cat, "t:creature", SortOrder::Name).expect("search 1");
    let r2 = search_cards(&cat, "t:creature", SortOrder::Name).expect("search 2");
    assert_eq!(r1.digest(), r2.digest());
}
