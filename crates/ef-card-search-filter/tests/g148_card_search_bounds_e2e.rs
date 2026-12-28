//! E2E tests for `ef-card-search-filter`: query sanitization, non-ASCII/control
//! rejection, color-identity subset soundness, and mana-value filtering.

#![forbid(unsafe_code)]

use ef_card_search_filter::{
    ArenaQueryError, WUBRG_MASK_ALL, check_ci_and_mv_pure, parse_arena_query,
    showcase_card_search_filter,
};

#[test]
fn search_query_sanitization_and_ci_mv_filtering_hold() {
    // Valid pure-ASCII Arena query parses cleanly.
    let parsed = parse_arena_query("id<=wu mv<=3 t:instant").expect("valid arena query");
    assert!(!parsed.clauses.is_empty());

    // Control characters and non-ASCII bytes fail closed.
    assert!(parse_arena_query("mv<=2\x00evil").is_err());
    assert!(matches!(
        parse_arena_query("t:creature \u{00e9}"),
        Err(ArenaQueryError::NonAsciiInput)
    ));

    // Color-identity subset & mana-value filter accuracy.
    // W=0x01, U=0x02, B=0x04, R=0x08, G=0x10; WU=0x03.
    assert_eq!(check_ci_and_mv_pure(0x03, 0x01, Some(3), 2), Ok(true));
    assert_eq!(check_ci_and_mv_pure(0x03, 0x04, Some(3), 2), Ok(false));
    assert_eq!(check_ci_and_mv_pure(0x03, 0x02, Some(3), 4), Ok(false));
    assert_eq!(
        check_ci_and_mv_pure(WUBRG_MASK_ALL, 0x1F, None, 10),
        Ok(true)
    );

    // Invalid CI mask (> 0x1F) fails closed.
    assert!(check_ci_and_mv_pure(0x20, 0x01, Some(3), 1).is_err());

    let showcase = showcase_card_search_filter();
    assert!(showcase.catalog_size > 0 && !showcase.digest.is_empty());
}
