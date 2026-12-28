//! Integration tests for bounded MTG Arena / Scryfall-style query parsing and
//! Commander color-identity subset filter guards.

use ef_card_search_filter::{
    ArenaColorFilter, ArenaQueryClause, ArenaQueryError, ColorSet, MAX_ARENA_CLAUSE_VALUE_BYTES,
    MAX_ARENA_QUERY_CLAUSES, MAX_MANA_VALUE_FILTER, MAX_QUERY_BYTES, QueryBoundsError, Rarity,
    SearchCard, check_arena_query_caps_pure, check_ci_and_mv_pure, evaluate_arena_query,
    is_valid_commander_subset_mask, parse_arena_query,
};

fn build_fixture_catalog() -> Vec<SearchCard> {
    vec![
        SearchCard::new(
            "c01",
            "Azorius Skymage",
            "{1}{W}{U}",
            3,
            ColorSet::WHITE.union(ColorSet::BLUE),
            "Creature - Human Wizard",
        )
        .with_printing("RAV", Rarity::Rare)
        .with_oracle("Flying. Whenever you cast an instant, draw a card."),
        SearchCard::new(
            "c02",
            "Sunblade Courier",
            "{W}",
            1,
            ColorSet::WHITE,
            "Creature - Human Soldier",
        )
        .with_printing("M21", Rarity::Uncommon)
        .with_oracle("First strike."),
        SearchCard::new(
            "c03",
            "Tidecaller Adept",
            "{2}{U}",
            3,
            ColorSet::BLUE,
            "Creature - Merfolk Wizard",
        )
        .with_printing("DOM", Rarity::Rare)
        .with_oracle("Whenever you cast a spell, scry 1 and draw a card."),
        SearchCard::new(
            "c04",
            "Boros Flameguard",
            "{W}{R}",
            2,
            ColorSet::WHITE.union(ColorSet::RED),
            "Creature - Human Knight",
        )
        .with_printing("GRN", Rarity::Rare)
        .with_oracle("Haste. Draw a card when it enters."),
        SearchCard::new(
            "c05",
            "Aether Compass",
            "{2}",
            2,
            ColorSet::EMPTY,
            "Artifact",
        )
        .with_color_identity(ColorSet::EMPTY)
        .with_printing("CMD", Rarity::Common)
        .with_oracle("Tap: Add one mana of any color in your commander's color identity."),
        SearchCard::new(
            "c06",
            "Grand Archive",
            "{4}{W}{U}",
            6,
            ColorSet::WHITE.union(ColorSet::BLUE),
            "Enchantment",
        )
        .with_printing("WAR", Rarity::Mythic)
        .with_oracle("At the beginning of your end step, draw a card."),
        SearchCard::new("c07", "Hybrid Relic", "{2}", 2, ColorSet::EMPTY, "Artifact")
            .with_color_identity(ColorSet::WHITE.union(ColorSet::BLACK))
            .with_printing("CMD", Rarity::Rare)
            .with_oracle("Tap: Gain 1 life or lose 1 life."),
    ]
}

#[test]
fn parses_all_supported_arena_clauses() {
    let q = parse_arena_query(
        r#"c:wu id<=wug mv<=3 t:"human wizard" o:"draw a card" r:rare f:commander"#,
    )
    .expect("valid query should parse");

    assert_eq!(q.clauses.len(), 7);
    assert!(q.commander_format);
    assert_eq!(q.color_identity_cap, Some(0b10011));
    assert_eq!(q.mana_value_cap, Some(3));
    assert_eq!(
        q.clauses[0],
        ArenaQueryClause::Color(ArenaColorFilter::Mask(0b00011))
    );
    assert_eq!(q.clauses[1], ArenaQueryClause::ColorIdentityMax(0b10011));
    assert_eq!(q.clauses[2], ArenaQueryClause::ManaValueMax(3));
    assert_eq!(
        q.clauses[3],
        ArenaQueryClause::TypeContains("human wizard".to_owned())
    );
    assert_eq!(
        q.clauses[4],
        ArenaQueryClause::OracleContains("draw a card".to_owned())
    );
    assert_eq!(q.clauses[5], ArenaQueryClause::Rarity(Rarity::Rare));
    assert_eq!(q.clauses[6], ArenaQueryClause::FormatCommander);
}

#[test]
fn filters_commander_ci_subset_and_is_deterministic() {
    let catalog = build_fixture_catalog();
    let mut reversed = catalog.clone();
    reversed.reverse();

    let res_fwd = evaluate_arena_query(&catalog, "id<=wu mv<=3 f:commander")
        .expect("query evaluation should succeed");
    let res_rev = evaluate_arena_query(&reversed, "id<=wu mv<=3 f:commander")
        .expect("reversed evaluation should succeed");

    // c04 has WR (off-color R), c06 has mv 6 (> 3), c07 has WB color identity (off-color B).
    assert_eq!(res_fwd.matched_card_ids, vec!["c01", "c02", "c03", "c05"]);
    assert_eq!(res_fwd.matched_card_ids, res_rev.matched_card_ids);
    assert_eq!(res_fwd.result_digest_hex, res_rev.result_digest_hex);
    assert_eq!(res_fwd.clause_count, 3);
}

#[test]
fn filters_color_colorless_multicolor_rarity_type_oracle() {
    let catalog = build_fixture_catalog();

    let colorless = evaluate_arena_query(&catalog, "c:c id<=wu").expect("colorless query");
    assert_eq!(colorless.matched_card_ids, vec!["c05"]);

    let multi = evaluate_arena_query(&catalog, "c:m mv<=3").expect("multicolor query");
    assert_eq!(multi.matched_card_ids, vec!["c01", "c04"]);

    let combo = evaluate_arena_query(
        &catalog,
        r#"c:wu id<=wu mv<=4 t:creature o:"draw a card" r:r f:commander"#,
    )
    .expect("combined query");
    assert_eq!(combo.matched_card_ids, vec!["c01"]);
}

#[test]
fn enforces_query_length_clause_and_value_caps() {
    let too_long = "t:a ".repeat((MAX_QUERY_BYTES / 4) + 2);
    assert!(matches!(
        parse_arena_query(&too_long),
        Err(ArenaQueryError::Bounds(
            QueryBoundsError::QueryTooLong { .. }
        ))
    ));

    let too_many_clauses = std::iter::repeat_n("r:c", MAX_ARENA_QUERY_CLAUSES + 1)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(matches!(
        parse_arena_query(&too_many_clauses),
        Err(ArenaQueryError::TooManyClauses { .. })
    ));

    let val_too_long = format!("o:{}", "x".repeat(MAX_ARENA_CLAUSE_VALUE_BYTES + 1));
    assert!(matches!(
        parse_arena_query(&val_too_long),
        Err(ArenaQueryError::ClauseValueTooLong { .. })
    ));

    let mv_too_large = format!("mv<={}", MAX_MANA_VALUE_FILTER + 1);
    assert!(matches!(
        parse_arena_query(&mv_too_large),
        Err(ArenaQueryError::ManaValueTooLarge { .. })
    ));
}

#[test]
fn rejects_malformed_and_unsupported_clauses() {
    assert!(matches!(
        parse_arena_query("bareword"),
        Err(ArenaQueryError::MissingOperator { .. })
    ));
    assert!(matches!(
        parse_arena_query("c:"),
        Err(ArenaQueryError::EmptyClauseValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("c:purple"),
        Err(ArenaQueryError::InvalidColorValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("id<=z"),
        Err(ArenaQueryError::InvalidColorIdentityValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("mv<=abc"),
        Err(ArenaQueryError::InvalidManaValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("r:legendary"),
        Err(ArenaQueryError::InvalidRarityValue { .. })
    ));
    assert!(matches!(
        parse_arena_query("f:modern"),
        Err(ArenaQueryError::UnsupportedFormat { .. })
    ));
    assert!(matches!(
        parse_arena_query("id:wu"),
        Err(ArenaQueryError::UnsupportedOperator { .. })
    ));
    assert!(matches!(
        parse_arena_query("mv:3"),
        Err(ArenaQueryError::UnsupportedOperator { .. })
    ));
    assert!(matches!(
        parse_arena_query(r#"o:"unterminated"#),
        Err(ArenaQueryError::Bounds(QueryBoundsError::UnterminatedQuote))
    ));

    let quoted_le = parse_arena_query(r#"o:"a<=b""#).expect("quoted <= should parse as oracle");
    assert_eq!(
        quoted_le.clauses,
        vec![ArenaQueryClause::OracleContains("a<=b".to_owned())]
    );
}

#[test]
fn pure_scalar_predicates_match_bounds_and_reject_reserved_bits() {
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

    assert_eq!(check_ci_and_mv_pure(0b00011, 0b00010, Some(3), 3), Ok(true));
    assert_eq!(
        check_ci_and_mv_pure(0b00011, 0b00110, Some(3), 2),
        Ok(false)
    );
    assert_eq!(
        check_ci_and_mv_pure(0b00011, 0b00001, Some(3), 4),
        Ok(false)
    );
    assert_eq!(
        check_ci_and_mv_pure(0b10_0000, 0b00001, None, 0),
        Err(0b10_0000)
    );
    assert_eq!(
        check_ci_and_mv_pure(0b00001, 0b10_0000, None, 0),
        Err(0b10_0000)
    );

    assert!(is_valid_commander_subset_mask(0b01101, 0b00101));
    assert!(!is_valid_commander_subset_mask(0b01101, 0b00010));
    assert!(!is_valid_commander_subset_mask(0b10_0000, 0));
}
