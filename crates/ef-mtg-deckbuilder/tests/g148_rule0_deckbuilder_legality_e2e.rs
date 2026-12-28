//! Clean-room E2E tests for custom Rule-0 banlist overrides, Commander color identity,
//! singleton/100-card legality, `DecklistVisibility` privacy filtering, and mana-curve stats.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_deckbuilder::{
    AnteRulesetMode, BanlistPolicy, CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat,
    DeckList, DeckSection, DecklistViewerRole, DecklistVisibility, ForgedVariantPolicy, Rarity,
    Rule0DiagnosticCode, Rule0DiagnosticConfig, build_mana_curve_buckets, can_read_decklist,
    compute_color_identity_pips_summary, compute_deck_analytics, validate_deck_legality,
    validate_deck_with_rule0,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};

fn make_entry(
    id: &str,
    name: &str,
    colors: &[Color],
    mv: u32,
    type_line: &str,
    land_kind: ef_mtg_deckbuilder::LandKind,
    legality: CommanderLegality,
) -> CatalogCardEntry {
    let cid = colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    });
    let mut color_pips = BTreeMap::new();
    for &c in colors {
        color_pips.insert(c, 1);
    }
    CatalogCardEntry {
        id: CardDefId::new(id),
        name: name.to_owned(),
        set_code: "G148".to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: cid,
        colors: cid,
        mana_value: mv,
        color_pips,
        rarity: Rarity::Rare,
        type_line: type_line.to_owned(),
        oracle_text: format!("Clean-room text for {name}."),
        path_tag: None,
        land_kind,
        is_legendary: legality != CommanderLegality::NotEligible,
        commander_legality: legality,
    }
}

fn build_commander_fixture() -> (DeckList, CardCatalogSnapshot) {
    let mut cards = vec![
        make_entry(
            "cmd_uw",
            "Azorius Captain",
            &[Color::White, Color::Blue],
            4,
            "Legendary Creature -- Human Soldier",
            ef_mtg_deckbuilder::LandKind::NonLand,
            CommanderLegality::Single,
        ),
        make_entry(
            "island",
            "Island",
            &[],
            0,
            "Basic Land -- Island",
            ef_mtg_deckbuilder::LandKind::BasicLand,
            CommanderLegality::NotEligible,
        ),
        make_entry(
            "plains",
            "Plains",
            &[],
            0,
            "Basic Land -- Plains",
            ef_mtg_deckbuilder::LandKind::BasicLand,
            CommanderLegality::NotEligible,
        ),
        make_entry(
            "banned_rock",
            "Vaulted Mox",
            &[],
            0,
            "Artifact",
            ef_mtg_deckbuilder::LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        make_entry(
            "offcolor_spell",
            "Ember Blast",
            &[Color::Red],
            2,
            "Instant",
            ef_mtg_deckbuilder::LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
    ];

    let mut deck = DeckList {
        name: Some("G148 Azorius Fixture".to_owned()),
        commander: vec![DeckEntry {
            quantity: 1,
            name: "Azorius Captain".to_owned(),
            set_code: None,
            collector_number: None,
        }],
        companion: Vec::new(),
        deck: Vec::new(),
        sideboard: Vec::new(),
        maybeboard: Vec::new(),
    };

    // Add 60 unique UW spells spanning MV 1..=7 to verify mana-curve & singleton legality.
    for i in 0..60u32 {
        let name = format!("Astral Spell {i}");
        let color = if i % 2 == 0 {
            Color::Blue
        } else {
            Color::White
        };
        let mv = (i % 7) + 1;
        cards.push(make_entry(
            &format!("sp_{i}"),
            &name,
            &[color],
            mv,
            "Instant",
            ef_mtg_deckbuilder::LandKind::NonLand,
            CommanderLegality::NotEligible,
        ));
        deck.deck.push(DeckEntry {
            quantity: 1,
            name,
            set_code: None,
            collector_number: None,
        });
    }

    // 39 basic lands => 1 commander + 60 spells + 39 lands = 100 exact.
    deck.deck.push(DeckEntry {
        quantity: 20,
        name: "Island".to_owned(),
        set_code: None,
        collector_number: None,
    });
    deck.deck.push(DeckEntry {
        quantity: 19,
        name: "Plains".to_owned(),
        set_code: None,
        collector_number: None,
    });

    (deck, CardCatalogSnapshot::new(cards))
}

#[test]
fn g148_custom_rule0_banlist_precedence_and_ante_starter_protection() {
    let (mut deck, catalog) = build_commander_fixture();
    // Replace one basic land with Vaulted Mox (keep exact 100 cards).
    if let Some(last) = deck.deck.last_mut() {
        last.quantity -= 1;
    }
    deck.deck.push(DeckEntry {
        quantity: 1,
        name: "Vaulted Mox".to_owned(),
        set_code: None,
        collector_number: None,
    });

    // Base legality passes (100 cards, UW color identity, singleton).
    assert!(validate_deck_legality(&deck, DeckFormat::Commander100, &catalog).is_legal);

    // Conflict: Vaulted Mox in BOTH house_banned_cards and unbanned_cards -> house ban wins!
    let mut standard_banned = BTreeSet::new();
    standard_banned.insert("Vaulted Mox".to_owned());
    let mut house_banned = BTreeSet::new();
    house_banned.insert("Vaulted Mox".to_owned());
    let mut unbanned = BTreeSet::new();
    unbanned.insert("Vaulted Mox".to_owned());

    let conflict_cfg = Rule0DiagnosticConfig {
        decklist_visibility: DecklistVisibility::Closed,
        ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
        attempt_stake_starter_deck: true,
        is_starter_deck: true,
        soulbound_cards: BTreeSet::new(),
        forged_variant_policy: ForgedVariantPolicy::TournamentNormalized,
        forged_card_count: 0,
        banlist: BanlistPolicy {
            standard_banned_cards: standard_banned.clone(),
            house_banned_cards: house_banned.clone(),
            unbanned_cards: unbanned.clone(),
            disable_banlist: false,
        },
        commander_pairing_overrides: BTreeMap::new(),
    };
    let conflict_rep =
        validate_deck_with_rule0(&deck, DeckFormat::Commander100, &catalog, &conflict_cfg);
    assert!(!conflict_rep.is_legal);
    assert!(
        conflict_rep
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::HouseBanOverridesUnban)
    );
    assert!(
        conflict_rep
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::HouseBannedCardViolation)
    );
    assert!(
        conflict_rep
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::SoulboundStarterStakeBlocked)
    );

    // Disable standardized banlist with NO house ban -> Vaulted Mox allowed, starter safe.
    let relaxed_cfg = Rule0DiagnosticConfig {
        attempt_stake_starter_deck: false,
        banlist: BanlistPolicy {
            standard_banned_cards: standard_banned,
            house_banned_cards: BTreeSet::new(),
            unbanned_cards: BTreeSet::new(),
            disable_banlist: true,
        },
        ..conflict_cfg
    };
    let relaxed_rep =
        validate_deck_with_rule0(&deck, DeckFormat::Commander100, &catalog, &relaxed_cfg);
    assert!(relaxed_rep.is_legal);
    assert!(
        relaxed_rep
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::BanlistDisabledNotice)
    );
}

#[test]
fn g148_commander_color_identity_singleton_visibility_and_mana_curve() {
    let (mut deck, catalog) = build_commander_fixture();

    // Closed visibility allows Owner & HostValidator only.
    assert!(can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::Owner
    ));
    assert!(can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::HostValidator
    ));
    assert!(!can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::Opponent
    ));
    assert!(!can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::Spectator
    ));
    assert!(can_read_decklist(
        DecklistVisibility::Open,
        DecklistViewerRole::Spectator
    ));

    // Exact analytics: 1 commander + 60 spells = 61 non-land, 39 lands, 100 total.
    let analytics = compute_deck_analytics(&deck, &catalog);
    assert_eq!(analytics.total_cards, 100);
    assert_eq!(analytics.nonland_cards, 61);
    assert_eq!(analytics.land_cards, 39);
    assert!(analytics.average_mana_value.is_finite() && analytics.average_mana_value > 0.0);

    let (buckets, peak) = build_mana_curve_buckets(&analytics.mana_curve, analytics.nonland_cards);
    assert!(peak.is_some());
    let share_sum: u32 = buckets.iter().map(|b| u32::from(b.share_bps)).sum();
    assert!(share_sum <= 10_000);

    let pips = compute_color_identity_pips_summary(&deck, &catalog);
    assert!(pips.total_colored_pips > 0);
    assert_eq!(pips.nonland_cards, 61);

    // Off-color card breaks Commander legality.
    deck.deck.push(DeckEntry {
        quantity: 1,
        name: "Ember Blast".to_owned(),
        set_code: None,
        collector_number: None,
    });
    assert!(!validate_deck_legality(&deck, DeckFormat::Commander100, &catalog).is_legal);

    // Duplicate non-basic card also breaks Commander singleton rule.
    deck.deck.pop();
    if let Some(spell) = deck.section(DeckSection::Deck).first().cloned() {
        deck.deck.push(spell);
    }
    assert!(!validate_deck_legality(&deck, DeckFormat::Commander100, &catalog).is_legal);
}
