//! G146.43 E2E tests for `ef-card-search-filter`.
//!
//! Covers control/invisible/bidi sanitization in Scryfall lexer, syntax error
//! snippets, and Commander/lapidary facet queries, alongside Arena query bounds
//! and 5-bit WUBRG color-identity soundness.

#![forbid(unsafe_code)]

use ef_card_search_filter::{
    ArenaQueryError, ColorSet, CommanderLapidaryFacetQuery, FacetGemCutTier, FacetIntaglioTier,
    FacetLegalityStatus, FacetedCommanderCard, MAX_QUERY_BYTES, QuerySpan, Rule0LegalityFilter,
    SortOrder, StarterProtectionFilter, TokenKind, evaluate_arena_query, parse_arena_query,
    parse_query, safe_snippet, sample_catalog, search_cards, search_commander_lapidary_facets,
    tokenize, validate_query_bounds,
};

#[test]
fn lexer_error_snippets_and_facets_strip_control_and_bidi_chars() {
    let tokens = tokenize("\u{202E}sol\u{200B} \"ring\x00\" t:\u{FEFF}artifact\x1b")
        .expect("tokenize hostile query");
    assert_eq!(tokens.len(), 3);
    assert!(matches!(&tokens[0].kind, TokenKind::Word(w) if w == "sol"));
    assert!(matches!(&tokens[1].kind, TokenKind::Quoted(q) if q == "ring"));
    assert!(matches!(
        &tokens[2].kind,
        TokenKind::Predicate { key, value, .. } if key == "t" && value == "artifact"
    ));

    let snippet = safe_snippet("abc\u{202E}\x00\u{200B}def", QuerySpan::new(0, 14));
    assert_eq!(snippet, "abcdef");

    let catalog = sample_catalog();
    let clean = search_cards(&catalog, "t:creature", SortOrder::Name).expect("clean search");
    let dirty = search_cards(&catalog, "t:\u{202E}creature\u{200B}\x07", SortOrder::Name)
        .expect("dirty search");
    assert_eq!(clean.matches, dirty.matches);
    assert_eq!(clean.matched_ids, dirty.matched_ids);
    assert_eq!(clean.facets, dirty.facets);

    let faceted = vec![FacetedCommanderCard {
        card_id: "c1".to_owned(),
        name: "Astral Sentinel".to_owned(),
        mana_value: 3,
        color_identity: ColorSet::from_bits(0b00001),
        has_gem_socket: true,
        cut_tier: FacetGemCutTier::Flawless,
        intaglio_tier: FacetIntaglioTier::EssexCrystalMasterwork,
        legality: FacetLegalityStatus::Legal,
        is_soulbound_starter: true,
        is_commander_eligible: true,
        mechanic_tags: vec!["ward".to_owned()],
    }];
    let res = search_commander_lapidary_facets(
        &faceted,
        &CommanderLapidaryFacetQuery {
            commander_ci_limit: Some(ColorSet::from_bits(0b00011)),
            name_substring: "\u{202E}astral\u{200B}\x00".to_owned(),
            gem_filter: Default::default(),
            legality_filter: Rule0LegalityFilter::LegalOrRule0,
            starter_filter: StarterProtectionFilter::SoulboundStarterOnly,
            required_mechanic_tags: vec!["\u{FEFF}ward\x1f".to_owned()],
            commander_eligible_only: true,
        },
    );
    assert_eq!(res.total_matches, 1);
    assert_eq!(res.matches[0].card_id, "c1");
}

#[test]
fn arena_parser_and_bounds_fail_closed_on_hostile_input() {
    assert_eq!(
        parse_arena_query("t:\u{202E}creature"),
        Err(ArenaQueryError::NonAsciiInput)
    );
    assert_eq!(
        parse_arena_query("t:crea\x00ture"),
        Err(ArenaQueryError::ControlCharInput)
    );
    assert!(validate_query_bounds(&"a".repeat(MAX_QUERY_BYTES + 1)).is_err());
    assert!(parse_query("(((t:land").is_err());

    let catalog = sample_catalog();
    let res = evaluate_arena_query(&catalog, "f:commander id<=wubrg mv<=5").expect("arena eval");
    assert_eq!(res.clause_count, 3);
    assert!(!res.result_digest_hex.is_empty());
}
