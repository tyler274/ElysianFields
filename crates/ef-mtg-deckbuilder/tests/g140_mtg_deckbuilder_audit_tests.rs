//! Regression tests for the `ef-mtg-deckbuilder` hardening audit.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_deckbuilder::{
    AnteRulesetMode, CanonicalPairKind, CanonicalRule0Input, CardCatalogSnapshot, CatalogCardEntry,
    DeckEntry, DeckFormat, DeckLegalityIssue, DeckList, DecklistViewerRole, DecklistVisibility,
    LandKind, Rarity, Rule0CardSpec, SideboardError, SideboardSwap, WUBRG_CI_R, WUBRG_CI_W,
    apply_sideboard_swap, compute_deck_analytics, validate_canonical_rule0, validate_deck_legality,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};

#[test]
fn sideboard_swap_handles_extreme_quantities_without_overflow_panic() {
    let mut deck = DeckList::new();
    deck.deck.push(DeckEntry::new(u32::MAX, "Plains"));
    deck.sideboard.push(DeckEntry::new(u32::MAX, "Plains"));
    deck.sideboard.push(DeckEntry::new(1, "Island"));

    let swap = SideboardSwap {
        out_main: vec!["Plains".to_owned()],
        in_sideboard: vec!["Island".to_owned()],
    };
    let err = apply_sideboard_swap(&deck, &swap, 60, 15).expect_err("exceeds sideboard cap");
    assert!(matches!(err, SideboardError::SideboardAboveMaximum { .. }));
}

#[test]
fn deck_analytics_saturates_extreme_quantities_and_stays_finite() {
    let mut pips = BTreeMap::new();
    pips.insert(Color::Red, u32::MAX);
    let card = CatalogCardEntry {
        id: CardDefId::new("audit-extreme"),
        name: "Extreme Bolt".to_owned(),
        set_code: "AUD".to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: ColorIdentity::from_color(Color::Red),
        colors: ColorIdentity::from_color(Color::Red),
        mana_value: 2,
        color_pips: pips,
        rarity: Rarity::Common,
        type_line: "Instant".to_owned(),
        oracle_text: "Deal 3 damage.".to_owned(),
        path_tag: None,
        land_kind: LandKind::NonLand,
        is_legendary: false,
        commander_legality: CommanderLegality::NotEligible,
    };
    let catalog = CardCatalogSnapshot::new(vec![card]);

    let mut deck = DeckList::new();
    deck.deck.push(DeckEntry::new(u32::MAX, "Extreme Bolt"));
    deck.deck.push(DeckEntry::new(10, "Extreme Bolt"));

    let analytics = compute_deck_analytics(&deck, &catalog);
    assert!(analytics.average_mana_value.is_finite());
    assert_eq!(
        analytics.total_cards,
        (u32::MAX as usize).saturating_add(10)
    );
    assert!(analytics.color_pips.get(&Color::Red).copied().unwrap_or(0) > 0);
}

#[test]
fn validate_deck_legality_deduplicates_unknown_cards_across_sections() {
    let catalog = CardCatalogSnapshot::new(Vec::new());
    let mut deck = DeckList::new();
    deck.deck.push(DeckEntry::new(2, "Mystery Card"));
    deck.sideboard.push(DeckEntry::new(1, "mystery card"));
    deck.deck.push(DeckEntry::new(58, "Plains"));

    let report = validate_deck_legality(&deck, DeckFormat::Standard60, &catalog);
    let unknown_count = report
        .issues
        .iter()
        .filter(|i| matches!(i, DeckLegalityIssue::UnknownCard { .. }))
        .count();
    assert_eq!(unknown_count, 1);
}

#[test]
fn canonical_rule0_closed_visibility_redacts_violations_for_opponent_and_spectator() {
    for viewer in [DecklistViewerRole::Opponent, DecklistViewerRole::Spectator] {
        let input = CanonicalRule0Input {
            visibility: DecklistVisibility::Closed,
            viewer,
            pair_kind: CanonicalPairKind::Single,
            primary_commander_ci: WUBRG_CI_W,
            secondary_commander_ci: None,
            ante_mode: AnteRulesetMode::Disabled,
            is_starter_deck: true,
            deck_cards: vec![Rule0CardSpec {
                name: "Hidden Red Threat".to_owned(),
                color_identity_mask: WUBRG_CI_R,
            }],
        };
        let res = validate_canonical_rule0(&input);
        assert!(res.cards_redacted);
        assert!(!res.is_legal);
        assert_eq!(res.ci_violation_count, 1);
        assert!(!res.leaks_any_canary(&["Hidden Red Threat"]));
        assert!(res.visible_card_names.is_empty());
        assert!(res.visible_violation_names.is_empty());
    }
}
