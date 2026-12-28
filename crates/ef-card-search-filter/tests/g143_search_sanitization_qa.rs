//! G143.32 QA suite for `ef-card-search-filter`.
//!
//! Covers Arena query clause/value/mana-value caps, malformed operator and
//! non-ASCII rejections, checked color-identity + mana-value filtering, and
//! catalog-order-independent deterministic digests.

#![forbid(unsafe_code)]

use ef_card_search_filter::{
    ArenaQueryError, MAX_ARENA_CLAUSE_VALUE_BYTES, MAX_ARENA_QUERY_CLAUSES, MAX_MANA_VALUE_FILTER,
    MAX_QUERY_BYTES, WUBRG_MASK_ALL, check_arena_query_caps_pure, check_ci_and_mv_pure,
    evaluate_arena_query, parse_arena_query, sample_catalog,
};

#[test]
fn arena_query_caps_mana_values_and_rejects_malformed_clauses() {
    assert!(check_arena_query_caps_pure(
        MAX_QUERY_BYTES,
        MAX_ARENA_QUERY_CLAUSES,
        MAX_ARENA_CLAUSE_VALUE_BYTES
    ));
    assert!(!check_arena_query_caps_pure(MAX_QUERY_BYTES + 1, 0, 0));
    assert!(!check_arena_query_caps_pure(
        0,
        MAX_ARENA_QUERY_CLAUSES + 1,
        0
    ));
    assert!(!check_arena_query_caps_pure(
        0,
        0,
        MAX_ARENA_CLAUSE_VALUE_BYTES + 1
    ));

    let too_many = vec!["t:a"; MAX_ARENA_QUERY_CLAUSES + 1].join(" ");
    assert!(matches!(
        parse_arena_query(&too_many),
        Err(ArenaQueryError::TooManyClauses { .. })
    ));

    let too_long_val = format!("o:{}", "x".repeat(MAX_ARENA_CLAUSE_VALUE_BYTES + 1));
    assert!(matches!(
        parse_arena_query(&too_long_val),
        Err(ArenaQueryError::ClauseValueTooLong { .. })
    ));

    let mv_over = format!("mv<={}", MAX_MANA_VALUE_FILTER + 1);
    assert!(matches!(
        parse_arena_query(&mv_over),
        Err(ArenaQueryError::ManaValueTooLarge { .. })
    ));

    assert!(matches!(
        parse_arena_query("mv<=abc"),
        Err(ArenaQueryError::InvalidManaValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("f:vintage"),
        Err(ArenaQueryError::UnsupportedFormat { .. })
    ));
    assert!(matches!(
        parse_arena_query("r:mythicx"),
        Err(ArenaQueryError::InvalidRarityValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("t:"),
        Err(ArenaQueryError::EmptyClauseValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("o:\"unclosed"),
        Err(ArenaQueryError::UnterminatedQuote | ArenaQueryError::Bounds(_))
    ));
    assert_eq!(
        parse_arena_query("o:\u{202E}evil"),
        Err(ArenaQueryError::NonAsciiInput)
    );
}

#[test]
fn arena_query_ci_and_mv_filtering_is_deterministic_across_catalog_orders() {
    assert_eq!(
        check_ci_and_mv_pure(WUBRG_MASK_ALL, 0b00110, Some(3), 3),
        Ok(true)
    );
    assert_eq!(
        check_ci_and_mv_pure(WUBRG_MASK_ALL, 0b00110, Some(3), 4),
        Ok(false)
    );
    assert_eq!(check_ci_and_mv_pure(0b00001, 0b00010, None, 1), Ok(false));
    assert!(check_ci_and_mv_pure(0b10_0000, 0, None, 0).is_err());
    assert!(check_ci_and_mv_pure(WUBRG_MASK_ALL, 0b10_0000, None, 0).is_err());

    let catalog = sample_catalog();
    let mut reversed = catalog.clone();
    reversed.reverse();

    let res_a = evaluate_arena_query(&catalog, "f:commander id<=wur mv<=4").expect("eval a");
    let res_b = evaluate_arena_query(&reversed, "f:commander id<=wur mv<=4").expect("eval b");
    assert_eq!(res_a.clause_count, 3);
    assert_eq!(res_a.result_digest_hex, res_b.result_digest_hex);
    assert_eq!(res_a.matched_card_ids, res_b.matched_card_ids);
}
