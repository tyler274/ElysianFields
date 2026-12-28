//! Targeted regression tests for live deckbuilder mana-curve histogram and
//! WUBRG color-identity pips summary previews.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckList, LandKind, Rarity,
    build_mana_curve_buckets, compute_color_identity_pips_summary, compute_deck_analytics_preview,
    parse_decklist,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};

fn make_identity(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

struct CardSeed<'a> {
    id: &'a str,
    name: &'a str,
    pips: &'a [(Color, u32)],
    identity_colors: &'a [Color],
    mana_value: u32,
    type_line: &'a str,
    land_kind: LandKind,
    commander_legality: CommanderLegality,
}

fn make_card(seed: CardSeed<'_>) -> CatalogCardEntry {
    let mut color_pips = BTreeMap::new();
    let mut printed_identity = ColorIdentity::EMPTY;
    for &(color, count) in seed.pips {
        color_pips.insert(color, count);
        if count > 0 {
            printed_identity = printed_identity.union(ColorIdentity::from_color(color));
        }
    }
    CatalogCardEntry {
        id: CardDefId::new(seed.id),
        name: seed.name.to_owned(),
        set_code: "TST".to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: make_identity(seed.identity_colors),
        colors: printed_identity,
        mana_value: seed.mana_value,
        color_pips,
        rarity: Rarity::Rare,
        type_line: seed.type_line.to_owned(),
        oracle_text: String::new(),
        path_tag: None,
        land_kind: seed.land_kind,
        is_legendary: seed.commander_legality != CommanderLegality::NotEligible,
        commander_legality: seed.commander_legality,
    }
}

fn test_catalog() -> CardCatalogSnapshot {
    CardCatalogSnapshot::new(vec![
        make_card(CardSeed {
            id: "cmd-azorius",
            name: "Orderly Tactician",
            pips: &[(Color::White, 1), (Color::Blue, 1)],
            identity_colors: &[Color::White, Color::Blue],
            mana_value: 4,
            type_line: "Legendary Creature - Human Advisor",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::Single,
        }),
        make_card(CardSeed {
            id: "spell-u",
            name: "Archive Counter",
            pips: &[(Color::Blue, 2)],
            identity_colors: &[Color::Blue],
            mana_value: 2,
            type_line: "Instant",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_card(CardSeed {
            id: "spell-w",
            name: "Dawn Guard",
            pips: &[(Color::White, 1)],
            identity_colors: &[Color::White],
            mana_value: 2,
            type_line: "Creature - Soldier",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_card(CardSeed {
            id: "artifact-0",
            name: "Zero Dynamo",
            pips: &[],
            identity_colors: &[],
            mana_value: 0,
            type_line: "Artifact",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_card(CardSeed {
            id: "titan-9",
            name: "Apex Engine",
            pips: &[],
            identity_colors: &[],
            mana_value: 9,
            type_line: "Artifact Creature - Construct",
            land_kind: LandKind::NonLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
        make_card(CardSeed {
            id: "land-green-id",
            name: "Wilderness Outpost",
            pips: &[],
            identity_colors: &[Color::Green],
            mana_value: 0,
            type_line: "Land",
            land_kind: LandKind::NonBasicLand,
            commander_legality: CommanderLegality::NotEligible,
        }),
    ])
}

#[test]
fn mana_curve_histogram_bucket_shares_and_tie_break_are_deterministic() {
    let mut curve = [0usize; 8];
    curve[2] = 2;
    curve[5] = 2;
    curve[7] = 1;
    let (buckets, peak) = build_mana_curve_buckets(&curve, 5);
    assert_eq!(peak, Some(2));
    assert_eq!(buckets[2].count, 2);
    assert_eq!(buckets[2].share_bps, 4_000);
    assert!(buckets[2].is_peak);
    assert_eq!(buckets[5].count, 2);
    assert_eq!(buckets[5].share_bps, 4_000);
    assert!(!buckets[5].is_peak);
    assert_eq!(buckets[7].count, 1);
    assert_eq!(buckets[7].share_bps, 2_000);
    assert_eq!(buckets[0].share_bps, 0);

    let (empty_buckets, empty_peak) = build_mana_curve_buckets(&[0; 8], 0);
    assert_eq!(empty_peak, None);
    assert!(empty_buckets.iter().all(|b| b.share_bps == 0 && !b.is_peak));
}

#[test]
fn color_identity_pips_summary_tracks_wubrg_shares_colorless_and_land_identity() {
    let catalog = test_catalog();
    let deck = parse_decklist(
        "Commander\n1 Orderly Tactician\n\nDeck\n2 Archive Counter\n1 Dawn Guard\n1 Zero Dynamo\n1 Apex Engine\n2 Wilderness Outpost\n",
    )
    .expect("valid decklist");

    let summary = compute_color_identity_pips_summary(&deck, &catalog);
    // W: 1 (commander) + 1 (Dawn Guard) = 2
    // U: 1 (commander) + 2*2 (Archive Counter) = 5
    assert_eq!(summary.white_pips, 2);
    assert_eq!(summary.blue_pips, 5);
    assert_eq!(summary.black_pips, 0);
    assert_eq!(summary.red_pips, 0);
    assert_eq!(summary.green_pips, 0);
    assert_eq!(summary.total_colored_pips, 7);
    assert_eq!(
        summary.pip_share_bps.get(&Color::White).copied(),
        Some(2_857)
    );
    assert_eq!(
        summary.pip_share_bps.get(&Color::Blue).copied(),
        Some(7_142)
    );
    assert_eq!(summary.pip_share_bps.get(&Color::Red).copied(), Some(0));
    assert_eq!(summary.colorless_nonland_cards, 2);
    assert_eq!(summary.multicolor_nonland_cards, 1);
    assert_eq!(summary.land_cards, 2);
    assert_eq!(summary.nonland_cards, 6);
    assert_eq!(
        summary.active_color_mask,
        make_identity(&[Color::White, Color::Blue, Color::Green])
    );
}

#[test]
fn deck_analytics_preview_counts_unknown_cards_and_round_trips_json() {
    let catalog = test_catalog();
    let mut deck = DeckList::new();
    deck.commander.push(DeckEntry::new(1, "Orderly Tactician"));
    deck.deck.push(DeckEntry::new(2, "Archive Counter"));
    deck.deck.push(DeckEntry::new(1, "Apex Engine"));
    deck.deck.push(DeckEntry::new(2, "Wilderness Outpost"));
    deck.deck.push(DeckEntry::new(3, "Unlisted Promo Card"));

    let preview = compute_deck_analytics_preview(&deck, &catalog);
    assert_eq!(preview.analytics.total_cards, 9);
    assert_eq!(preview.analytics.nonland_cards, 4);
    assert_eq!(preview.analytics.land_cards, 2);
    assert_eq!(preview.unknown_cards, 3);
    assert_eq!(preview.land_share_bps, 3_333);
    assert_eq!(preview.peak_mana_value_bucket, Some(2));
    assert_eq!(preview.curve_buckets[2].count, 2);
    assert_eq!(preview.curve_buckets[7].count, 1);

    let json = serde_json::to_string(&preview).expect("serialize preview");
    let decoded: ef_mtg_deckbuilder::DeckAnalyticsPreview =
        serde_json::from_str(&json).expect("deserialize preview");
    assert_eq!(preview, decoded);
}
