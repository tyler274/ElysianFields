#![forbid(unsafe_code)]

//! Integration QA covering Scryfall/Arena query parser bounds, 5-bit WUBRG
//! color-identity subset soundness, predicate filtering, order-independent
//! result digests, and deterministic showcase outputs.

use ef_card_search_filter::{
    ArenaQueryError, MAX_ARENA_CLAUSE_VALUE_BYTES, MAX_ARENA_QUERY_CLAUSES, MAX_MANA_VALUE_FILTER,
    MAX_QUERY_BYTES, MAX_QUERY_NESTING_DEPTH, MAX_QUERY_TOKENS, QueryBoundsError, SortOrder,
    WUBRG_MASK_ALL, card_matches_commander_ci_checked, check_arena_query_caps_pure,
    check_ci_and_mv_pure, compute_sorted_result_digest_hex, evaluate_arena_query,
    parse_arena_query, parse_wubrg_ci_mask, sample_catalog, search_cards,
    showcase_card_search_filter, showcase_card_search_filter_json, validate_query_bounds,
};

#[test]
fn query_bounds_and_arena_clause_limits_fail_closed() {
    assert!(validate_query_bounds("id<=wu mv<=3 t:instant").is_ok());

    let too_long = "a".repeat(MAX_QUERY_BYTES + 1);
    assert_eq!(
        validate_query_bounds(&too_long),
        Err(QueryBoundsError::QueryTooLong {
            len: MAX_QUERY_BYTES + 1,
            max: MAX_QUERY_BYTES,
        })
    );

    let too_nested = format!(
        "{}c:u{}",
        "(".repeat(MAX_QUERY_NESTING_DEPTH + 1),
        ")".repeat(MAX_QUERY_NESTING_DEPTH + 1)
    );
    assert!(matches!(
        validate_query_bounds(&too_nested),
        Err(QueryBoundsError::NestingTooDeep { .. })
    ));

    assert_eq!(
        validate_query_bounds("c:u)"),
        Err(QueryBoundsError::UnbalancedParenClose)
    );
    assert_eq!(
        validate_query_bounds("(c:u"),
        Err(QueryBoundsError::UnbalancedParenOpen { unclosed: 1 })
    );
    assert_eq!(
        validate_query_bounds("o:\"unclosed"),
        Err(QueryBoundsError::UnterminatedQuote)
    );

    let many_tokens = (0..=MAX_QUERY_TOKENS)
        .map(|_| "c:u")
        .collect::<Vec<_>>()
        .join(" ");
    assert!(matches!(
        validate_query_bounds(&many_tokens),
        Err(QueryBoundsError::TooManyTokens { .. })
    ));

    assert!(check_arena_query_caps_pure(
        MAX_QUERY_BYTES,
        MAX_ARENA_QUERY_CLAUSES,
        MAX_ARENA_CLAUSE_VALUE_BYTES
    ));
    assert!(!check_arena_query_caps_pure(MAX_QUERY_BYTES + 1, 1, 1));
    assert!(!check_arena_query_caps_pure(
        10,
        MAX_ARENA_QUERY_CLAUSES + 1,
        1
    ));
    assert!(!check_arena_query_caps_pure(
        10,
        1,
        MAX_ARENA_CLAUSE_VALUE_BYTES + 1
    ));

    assert!(matches!(
        parse_arena_query(&format!("mv<={}", MAX_MANA_VALUE_FILTER + 1)),
        Err(ArenaQueryError::ManaValueTooLarge { .. })
    ));
    assert!(matches!(
        parse_arena_query("f:vintage"),
        Err(ArenaQueryError::UnsupportedFormat { .. })
    ));
    assert!(matches!(
        parse_arena_query("t:caf\u{00e9}"),
        Err(ArenaQueryError::NonAsciiInput)
    ));
    assert!(parse_arena_query("c:u").is_ok());
}

#[test]
fn wubrg_ci_subset_soundness_and_arena_predicate_eval_hold() {
    assert_eq!(parse_wubrg_ci_mask("c"), Some(0));
    assert_eq!(parse_wubrg_ci_mask("wu"), Some(0b00011));
    assert_eq!(parse_wubrg_ci_mask("wubrg"), Some(WUBRG_MASK_ALL));
    assert_eq!(parse_wubrg_ci_mask("z"), None);

    assert_eq!(
        card_matches_commander_ci_checked(0b00011, 0b00010),
        Ok(true)
    );
    assert_eq!(
        card_matches_commander_ci_checked(0b00011, 0b01000),
        Ok(false)
    );
    assert_eq!(
        card_matches_commander_ci_checked(0b10_0000, 0),
        Err(0b10_0000)
    );
    assert_eq!(
        card_matches_commander_ci_checked(0, 0b10_0000),
        Err(0b10_0000)
    );

    assert_eq!(check_ci_and_mv_pure(0b00011, 0b00001, Some(3), 3), Ok(true));
    assert_eq!(
        check_ci_and_mv_pure(0b00011, 0b00001, Some(3), 4),
        Ok(false)
    );
    assert_eq!(
        check_ci_and_mv_pure(0b100_0000, 0, None, 1),
        Err(0b100_0000)
    );

    let catalog = sample_catalog();
    let res = evaluate_arena_query(&catalog, "id<=wu mv<=3 f:commander").expect("eval arena");
    assert_eq!(res.clause_count, 3);
    assert!(!res.matched_card_ids.is_empty());
    let mut sorted = res.matched_card_ids.clone();
    sorted.sort();
    assert_eq!(res.matched_card_ids, sorted);

    let full = search_cards(&catalog, "c<=u mv<=3", SortOrder::Name).expect("search cards");
    assert!(!full.matches.is_empty());
    assert!(full.matches.iter().all(|c| c.mana_value <= 3));
}

#[test]
fn result_digests_and_showcase_json_are_order_independent_and_ascii() {
    let d1 = compute_sorted_result_digest_hex(&["c", "a", "b", "a"]);
    let d2 = compute_sorted_result_digest_hex(&["b", "c", "a"]);
    assert_eq!(d1, d2);
    assert_eq!(d1.len(), 16);

    let s1 = showcase_card_search_filter();
    let s2 = showcase_card_search_filter();
    assert_eq!(s1, s2);

    let json = showcase_card_search_filter_json();
    assert!(json.is_ascii());
}
