//! Integration tests for `DeckTester`: positive & negative diagnostics,
//! Commander/Partner checks, Companion constraints, and Rule-0 banlist overrides.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_deckbuilder::{
    BanlistPolicy, CardCatalogSnapshot, CatalogCardEntry, CompanionRequirement, DeckFormat,
    DeckSection, DeckTester, DeckTesterError, LandKind, Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};

fn ci(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn make_card(
    id: &str,
    name: &str,
    colors: &[Color],
    mv: u32,
    type_line: &str,
    land_kind: LandKind,
    commander_legality: CommanderLegality,
) -> CatalogCardEntry {
    CatalogCardEntry {
        id: CardDefId::new(id),
        name: name.to_owned(),
        set_code: "TST".to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: ci(colors),
        colors: ci(colors),
        mana_value: mv,
        color_pips: BTreeMap::new(),
        rarity: Rarity::Rare,
        type_line: type_line.to_owned(),
        oracle_text: String::new(),
        path_tag: None,
        land_kind,
        is_legendary: commander_legality != CommanderLegality::NotEligible,
        commander_legality,
    }
}

fn test_catalog() -> CardCatalogSnapshot {
    CardCatalogSnapshot::new(vec![
        make_card(
            "cmd_a",
            "Aura Conductor",
            &[Color::White, Color::Blue],
            4,
            "Legendary Creature - Wizard",
            LandKind::NonLand,
            CommanderLegality::Single,
        ),
        make_card(
            "partner_1",
            "Red Captain",
            &[Color::Red],
            3,
            "Legendary Creature - Rogue",
            LandKind::NonLand,
            CommanderLegality::Partner,
        ),
        make_card(
            "partner_2",
            "White Squire",
            &[Color::White],
            2,
            "Legendary Creature - Soldier",
            LandKind::NonLand,
            CommanderLegality::Partner,
        ),
        make_card(
            "comp_mv2",
            "Lumen Companion",
            &[Color::White],
            3,
            "Creature - Nightmare Cat",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        make_card(
            "comp_black",
            "Shadow Companion",
            &[Color::Black],
            3,
            "Creature - Shade",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        make_card(
            "sol_ring",
            "Sol Ring",
            &[],
            1,
            "Artifact",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        make_card(
            "bolt",
            "Lightning Bolt",
            &[Color::Red],
            1,
            "Instant",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        make_card(
            "heavy",
            "Starlight Leviathan",
            &[Color::Blue],
            7,
            "Creature - Leviathan",
            LandKind::NonLand,
            CommanderLegality::NotEligible,
        ),
        make_card(
            "plains",
            "Plains",
            &[],
            0,
            "Basic Land - Plains",
            LandKind::BasicLand,
            CommanderLegality::NotEligible,
        ),
    ])
}

#[test]
fn deck_tester_enforces_commander_rule0_banlist_and_negative_diagnostics() {
    let cat = test_catalog();
    let mut tester = DeckTester::new(DeckFormat::Commander100);
    let _ = tester.with_name("Azorius Control Test");
    let _ = tester.add_commander("Aura Conductor").expect("cmd");
    let _ = tester
        .add_cards(DeckSection::Deck, "Sol Ring", 1)
        .expect("sol ring");
    let _ = tester
        .add_cards(DeckSection::Deck, "Plains", 98)
        .expect("plains");

    assert!(tester.assert_commander_legality(&cat).is_ok());
    let valid_res = tester.assert_deck_valid(&cat).expect("valid deck");
    assert_eq!(valid_res.mainboard_count, 99);
    assert_eq!(valid_res.commander_count, 1);

    // Rule-0 house ban overrides default legality with deterministic diagnostic.
    let mut house_banned = BTreeSet::new();
    let _ = house_banned.insert("Sol Ring".to_owned());
    let _ = tester.with_banlist(BanlistPolicy {
        house_banned_cards: house_banned,
        ..BanlistPolicy::default()
    });
    let invalid_res = tester
        .assert_deck_invalid_containing(&cat, "sol ring")
        .expect("must catch house ban");
    assert!(!invalid_res.is_legal);

    // Missing expected substring fails loudly instead of silently passing.
    assert!(matches!(
        tester.assert_deck_invalid_containing(&cat, "nonexistent_reason"),
        Err(DeckTesterError::ExpectedDiagnosticMissing { .. })
    ));

    // Clear house ban; off-color card must still fail Commander color identity.
    let _ = tester.with_banlist(BanlistPolicy::default());
    let _ = tester
        .add_cards(DeckSection::Deck, "Lightning Bolt", 1)
        .expect("bolt");
    assert!(
        tester
            .assert_deck_invalid_containing(&cat, "Lightning Bolt")
            .is_ok()
    );
}

#[test]
fn deck_tester_validates_partner_and_companion_constraints() {
    let cat = test_catalog();
    let mut partner = DeckTester::new(DeckFormat::Commander100);
    let _ = partner.add_commander("Red Captain").expect("p1");
    let _ = partner.add_commander("White Squire").expect("p2");
    let _ = partner
        .add_cards(DeckSection::Deck, "Lightning Bolt", 1)
        .expect("bolt");
    let _ = partner
        .add_cards(DeckSection::Deck, "Plains", 97)
        .expect("plains");
    assert!(partner.assert_commander_legality(&cat).is_ok());
    assert!(partner.assert_deck_valid(&cat).is_ok());

    // Ineligible commander rejected loudly.
    let mut bad_cmd = DeckTester::new(DeckFormat::Commander100);
    let _ = bad_cmd.add_commander("Sol Ring").expect("cmd");
    let _ = bad_cmd
        .add_cards(DeckSection::Deck, "Plains", 99)
        .expect("plains");
    assert!(matches!(
        bad_cmd.assert_commander_legality(&cat),
        Err(DeckTesterError::InvalidCommander { .. })
    ));

    // Companion off-color check fails closed.
    let mut off_comp = DeckTester::new(DeckFormat::Commander100);
    let _ = off_comp.add_commander("Aura Conductor").expect("cmd");
    let _ = off_comp.add_companion("Shadow Companion").expect("comp");
    let _ = off_comp
        .add_cards(DeckSection::Deck, "Plains", 99)
        .expect("plains");
    assert!(matches!(
        off_comp.assert_companion_legality(&cat),
        Err(DeckTesterError::InvalidCompanion { .. })
    ));

    // Companion MV cap catches Starlight Leviathan (MV 7 > cap 2).
    let mut mv_comp = DeckTester::new(DeckFormat::Commander100);
    let _ = mv_comp.add_commander("Aura Conductor").expect("cmd");
    let _ = mv_comp.add_companion("Lumen Companion").expect("comp");
    let _ = mv_comp.with_companion_requirement(CompanionRequirement {
        card_name: "Lumen Companion".to_owned(),
        max_nonland_mana_value: Some(2),
        require_singleton: true,
        require_even_mv: false,
        require_odd_mv: false,
    });
    let _ = mv_comp
        .add_cards(DeckSection::Deck, "Starlight Leviathan", 1)
        .expect("heavy");
    let _ = mv_comp
        .add_cards(DeckSection::Deck, "Plains", 98)
        .expect("plains");
    assert!(matches!(
        mv_comp.assert_companion_legality(&cat),
        Err(DeckTesterError::InvalidCompanion { .. })
    ));

    // Sideboard & section count assertions.
    let _ = mv_comp.add_sideboard("Sol Ring", 2).expect("sb");
    assert!(
        mv_comp
            .assert_section_count(DeckSection::Sideboard, 2)
            .is_ok()
    );
    assert!(matches!(
        mv_comp.assert_section_count(DeckSection::Sideboard, 15),
        Err(DeckTesterError::CardCountMismatch { .. })
    ));
}
