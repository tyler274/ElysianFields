use std::collections::BTreeSet;

use ef_mtg_deckbuilder::{
    AnteRulesetMode, BanlistPolicy, CardCatalogSnapshot, CatalogCardEntry, CommanderPairingKind,
    DeckEntry, DeckFormat, DeckList, DecklistVisibility, ForgedVariantPolicy, LandKind, Rarity,
    Rule0DiagnosticCode, Rule0DiagnosticConfig, Rule0DiagnosticSeverity, validate_deck_with_rule0,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};
use std::collections::BTreeMap;

fn cid(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn card(
    id: &str,
    name: &str,
    colors: &[Color],
    type_line: &str,
    oracle_text: &str,
    land_kind: LandKind,
    commander_legality: CommanderLegality,
) -> CatalogCardEntry {
    let identity = cid(colors);
    CatalogCardEntry {
        id: CardDefId::new(id),
        name: name.to_owned(),
        set_code: "TST".to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: identity,
        colors: identity,
        mana_value: usize::from(land_kind == LandKind::NonLand) as u32 * 2,
        color_pips: BTreeMap::new(),
        rarity: Rarity::Rare,
        type_line: type_line.to_owned(),
        oracle_text: oracle_text.to_owned(),
        path_tag: None,
        land_kind,
        is_legendary: type_line.contains("Legendary"),
        commander_legality,
    }
}

fn test_catalog() -> CardCatalogSnapshot {
    CardCatalogSnapshot::new(vec![
        card(
            "wilson",
            "Wilson, Refined Grizzly",
            &[Color::Green],
            "Legendary Creature - Bear Warrior",
            "Choose a Background",
            LandKind::NonLand,
            CommanderLegality::Single,
        ),
        card(
            "raised",
            "Raised by Giants",
            &[Color::Green],
            "Legendary Enchantment - Background",
            "Commander creatures you own have base power and toughness 10/10.",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "agent-iron",
            "Agent of the Iron Throne",
            &[Color::Black],
            "Legendary Enchantment - Background",
            "Commander creatures you own have whenever an artifact or creature you control is put into a graveyard...",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "tenth-doc",
            "The Tenth Doctor",
            &[Color::Blue, Color::Red],
            "Legendary Creature - Time Lord Doctor",
            "Allons-y!",
            LandKind::NonLand,
            CommanderLegality::Single,
        ),
        card(
            "rose",
            "Rose Tyler",
            &[Color::White],
            "Legendary Creature - Human",
            "Doctor's companion",
            LandKind::NonLand,
            CommanderLegality::Single,
        ),
        card(
            "partner-a",
            "Pir, Imaginative Rascal",
            &[Color::Green],
            "Legendary Creature - Human",
            "Partner with Toothy, Imaginary Friend",
            LandKind::NonLand,
            CommanderLegality::Partner,
        ),
        card(
            "partner-b",
            "Toothy, Imaginary Friend",
            &[Color::Blue],
            "Legendary Creature - Illusion",
            "Partner with Pir, Imaginative Rascal",
            LandKind::NonLand,
            CommanderLegality::Partner,
        ),
        card(
            "sol-ring",
            "Sol Ring",
            &[],
            "Artifact",
            "Tap: Add CC.",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "mana-crypt",
            "Mana Crypt",
            &[],
            "Artifact",
            "At the beginning of your upkeep, flip a coin.",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "bolt",
            "Lightning Bolt",
            &[Color::Red],
            "Instant",
            "Deal 3 damage.",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "murder",
            "Murder",
            &[Color::Black],
            "Instant",
            "Destroy target creature.",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "swamp",
            "Swamp",
            &[],
            "Basic Land - Swamp",
            "",
            LandKind::BasicLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "forest",
            "Forest",
            &[],
            "Basic Land - Forest",
            "",
            LandKind::BasicLand,
            CommanderLegality::NotEligible,
        ),
        card(
            "plains",
            "Plains",
            &[],
            "Basic Land - Plains",
            "",
            LandKind::BasicLand,
            CommanderLegality::NotEligible,
        ),
    ])
}

#[test]
fn rule0_banlist_standard_unban_house_ban_and_disable_precedence() {
    let catalog = test_catalog();
    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Wilson, Refined Grizzly"));
    deck.deck.push(DeckEntry::new(1, "Mana Crypt"));
    deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    deck.deck.push(DeckEntry::new(97, "Forest"));

    // 1. Standardized ban blocks Mana Crypt.
    let mut std_banned = BTreeSet::new();
    std_banned.insert("Mana Crypt".to_owned());
    let cfg = Rule0DiagnosticConfig {
        banlist: BanlistPolicy {
            standard_banned_cards: std_banned.clone(),
            ..BanlistPolicy::default()
        },
        ..Rule0DiagnosticConfig::default()
    };
    let rep = validate_deck_with_rule0(&deck, DeckFormat::Commander100, &catalog, &cfg);
    assert!(!rep.is_legal);
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::StandardBanlistViolation)
    );

    // 2. Unbanning Mana Crypt makes deck legal with Info notice.
    let mut unbanned = BTreeSet::new();
    unbanned.insert("Mana Crypt".to_owned());
    let cfg_unban = Rule0DiagnosticConfig {
        banlist: BanlistPolicy {
            standard_banned_cards: std_banned.clone(),
            unbanned_cards: unbanned.clone(),
            ..BanlistPolicy::default()
        },
        ..Rule0DiagnosticConfig::default()
    };
    let rep_unban = validate_deck_with_rule0(&deck, DeckFormat::Commander100, &catalog, &cfg_unban);
    assert!(rep_unban.is_legal, "summary: {:?}", rep_unban.summary_lines);
    assert!(
        rep_unban
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::Rule0UnbannedCardNotice)
    );

    // 3. House ban overrides both unbanned_cards and disable_banlist.
    let mut house_banned = BTreeSet::new();
    house_banned.insert("Mana Crypt".to_owned());
    house_banned.insert("Sol Ring".to_owned());
    let cfg_override = Rule0DiagnosticConfig {
        banlist: BanlistPolicy {
            standard_banned_cards: std_banned,
            disable_banlist: true,
            unbanned_cards: unbanned,
            house_banned_cards: house_banned,
        },
        ..Rule0DiagnosticConfig::default()
    };
    let rep_override =
        validate_deck_with_rule0(&deck, DeckFormat::Commander100, &catalog, &cfg_override);
    assert!(!rep_override.is_legal);
    assert!(
        rep_override
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::HouseBanOverridesUnban)
    );
    assert!(
        rep_override
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::BanlistDisabledNotice)
    );
    assert_eq!(
        rep_override
            .diagnostics
            .iter()
            .filter(|d| d.code == Rule0DiagnosticCode::HouseBannedCardViolation)
            .count(),
        2
    );
}

#[test]
fn rule0_visibility_ante_soulbound_starter_and_forged_summaries() {
    let catalog = test_catalog();
    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Wilson, Refined Grizzly"));
    deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    deck.deck.push(DeckEntry::new(98, "Forest"));

    // Defaults: Closed, Disabled, TournamentNormalized.
    assert_eq!(
        serde_json::to_string(&DecklistVisibility::Closed).unwrap(),
        "\"closed\""
    );
    assert_eq!(
        serde_json::to_string(&AnteRulesetMode::Disabled).unwrap(),
        "\"disabled\""
    );
    assert_eq!(
        serde_json::to_string(&ForgedVariantPolicy::TournamentNormalized).unwrap(),
        "\"tournament_normalized\""
    );

    let cfg = Rule0DiagnosticConfig {
        decklist_visibility: DecklistVisibility::Open,
        ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
        forged_variant_policy: ForgedVariantPolicy::TournamentNormalized,
        is_starter_deck: true,
        attempt_stake_starter_deck: true,
        forged_card_count: 3,
        ..Rule0DiagnosticConfig::default()
    };
    let rep = validate_deck_with_rule0(&deck, DeckFormat::Commander100, &catalog, &cfg);
    assert!(!rep.is_legal);
    assert!(rep.diagnostics.iter().any(|d| {
        d.code == Rule0DiagnosticCode::DecklistVisibilityNotice && d.message.contains("OPEN")
    }));
    assert!(
        rep.diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::AnteUnanimousConsentNotice)
    );
    assert!(rep.diagnostics.iter().any(|d| {
        d.code == Rule0DiagnosticCode::SoulboundStarterStakeBlocked
            && d.severity == Rule0DiagnosticSeverity::Error
    }));
    assert!(rep.diagnostics.iter().any(|d| {
        d.code == Rule0DiagnosticCode::ForgedNormalizationSummary
            && d.message.contains("TOURNAMENT_NORMALIZED")
            && d.message.contains("3 forged card(s)")
    }));

    // Verify all lines and serialized JSON are pure ASCII.
    for line in &rep.summary_lines {
        assert!(line.is_ascii(), "non-ASCII line: {line}");
    }
    let json = serde_json::to_string_pretty(&rep).expect("serialize report");
    assert!(json.is_ascii(), "non-ASCII JSON report");
}

#[test]
fn rule0_multi_commander_color_identity_unions() {
    let catalog = test_catalog();

    // 1. Choose a Background + Black Background = BG union (Murder legal, Bolt rejected).
    let mut bg_deck = DeckList::new();
    bg_deck
        .commander
        .push(DeckEntry::new(1, "Wilson, Refined Grizzly"));
    bg_deck
        .commander
        .push(DeckEntry::new(1, "Agent of the Iron Throne"));
    bg_deck.deck.push(DeckEntry::new(1, "Murder"));
    bg_deck.deck.push(DeckEntry::new(97, "Forest"));
    let bg_rep = validate_deck_with_rule0(
        &bg_deck,
        DeckFormat::Commander100,
        &catalog,
        &Rule0DiagnosticConfig::default(),
    );
    assert!(bg_rep.is_legal, "summary: {:?}", bg_rep.summary_lines);
    assert_eq!(
        bg_rep.effective_commander_identity,
        cid(&[Color::Green, Color::Black])
    );

    // 2. Doctor's Companion + Time Lord Doctor = URW union.
    let mut doc_deck = DeckList::new();
    doc_deck
        .commander
        .push(DeckEntry::new(1, "The Tenth Doctor"));
    doc_deck.commander.push(DeckEntry::new(1, "Rose Tyler"));
    doc_deck.deck.push(DeckEntry::new(1, "Lightning Bolt"));
    doc_deck.deck.push(DeckEntry::new(97, "Plains"));
    let doc_rep = validate_deck_with_rule0(
        &doc_deck,
        DeckFormat::Commander100,
        &catalog,
        &Rule0DiagnosticConfig::default(),
    );
    assert!(doc_rep.is_legal, "summary: {:?}", doc_rep.summary_lines);
    assert_eq!(
        doc_rep.effective_commander_identity,
        cid(&[Color::White, Color::Blue, Color::Red])
    );

    // 3. Partner With matching pair = UG union.
    let mut pw_deck = DeckList::new();
    pw_deck
        .commander
        .push(DeckEntry::new(1, "Pir, Imaginative Rascal"));
    pw_deck
        .commander
        .push(DeckEntry::new(1, "Toothy, Imaginary Friend"));
    pw_deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    pw_deck.deck.push(DeckEntry::new(97, "Forest"));
    let pw_rep = validate_deck_with_rule0(
        &pw_deck,
        DeckFormat::Commander100,
        &catalog,
        &Rule0DiagnosticConfig::default(),
    );
    assert!(pw_rep.is_legal, "summary: {:?}", pw_rep.summary_lines);
    assert_eq!(
        pw_rep.effective_commander_identity,
        cid(&[Color::Green, Color::Blue])
    );

    // 4. Incompatible pair with explicit override fails closed.
    let mut bad_deck = DeckList::new();
    bad_deck
        .commander
        .push(DeckEntry::new(1, "Wilson, Refined Grizzly"));
    bad_deck.commander.push(DeckEntry::new(1, "Rose Tyler"));
    bad_deck.deck.push(DeckEntry::new(98, "Forest"));
    let mut overrides = BTreeMap::new();
    overrides.insert(
        "rose tyler".to_owned(),
        CommanderPairingKind::DoctorsCompanion,
    );
    let bad_rep = validate_deck_with_rule0(
        &bad_deck,
        DeckFormat::Commander100,
        &catalog,
        &Rule0DiagnosticConfig {
            commander_pairing_overrides: overrides,
            ..Rule0DiagnosticConfig::default()
        },
    );
    assert!(!bad_rep.is_legal);
    assert!(
        bad_rep
            .diagnostics
            .iter()
            .any(|d| d.code == Rule0DiagnosticCode::IncompatibleMultiCommanders)
    );
}
