//! Integration tests for `ef-format-ruleset-engine`.

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    CardIssue, CardLegalityStatus, CardRule0Badge, CommanderMode, DeckIssue, EffectiveRuleset,
    FormatId, LobbyRulesetOverride, RarityRestriction, Rule0DiffKind, RulesetError,
    all_builtin_rulesets, apply_ruleset_override, builtin_ruleset, default_extended_catalog,
    is_card_legal_in_ruleset, run_format_ruleset_engine_showcase,
    run_format_ruleset_engine_showcase_json, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList, Rarity, parse_decklist};
use ef_mtg_rules::{Color, ColorIdentity};

fn ci(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn valid_commander_deck() -> DeckList {
    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    deck.deck.push(DeckEntry::new(1, "Counterspell"));
    deck.deck.push(DeckEntry::new(1, "Brainstorm"));
    deck.deck.push(DeckEntry::new(1, "Rhystic Study"));
    deck.deck.push(DeckEntry::new(1, "Command Tower"));
    deck.deck.push(DeckEntry::new(1, "Arcane Signet"));
    deck.deck.push(DeckEntry::new(93, "Island"));
    deck
}

#[test]
fn test_01_all_thirteen_builtin_formats_registered_with_unique_slugs() {
    let rulesets = all_builtin_rulesets();
    assert_eq!(rulesets.len(), 13);
    let slugs: BTreeSet<&str> = rulesets.iter().map(|r| r.format_id.slug()).collect();
    assert_eq!(slugs.len(), 13);
    for id in FormatId::ALL {
        assert_eq!(FormatId::parse_slug(id.slug()), Some(id));
        assert!(!id.display_name().is_empty());
    }
    assert_eq!(FormatId::parse_slug("edh"), Some(FormatId::Commander));
    assert_eq!(FormatId::parse_slug("pdh"), Some(FormatId::PauperCommander));
    assert_eq!(
        FormatId::parse_slug("tiny_leaders"),
        Some(FormatId::TinyLeaders)
    );
    assert_eq!(FormatId::parse_slug("unknown-format"), None);
}

#[test]
fn test_02_commander_baseline_parameters_and_iconic_banlist() {
    let r = builtin_ruleset(FormatId::Commander);
    assert_eq!(r.starting_life, 40);
    assert_eq!(r.deck_size.min_deck_size, 100);
    assert_eq!(r.deck_size.max_deck_size, Some(100));
    assert_eq!(r.deck_size.copy_limit, Some(1));
    assert!(r.commander.color_identity.enforce_color_identity);
    assert_eq!(r.commander.mode, CommanderMode::SingleOrPartner);
    for banned in [
        "Black Lotus",
        "Mox Pearl",
        "Mox Sapphire",
        "Mox Jet",
        "Mox Ruby",
        "Mox Emerald",
        "Time Walk",
        "Ancestral Recall",
        "Mana Crypt",
        "Dockside Extortionist",
        "Jeweled Lotus",
        "Nadu, Winged Wisdom",
        "Prophet of Kruphix",
        "Tolarian Academy",
        "Emrakul, the Aeons Torn",
    ] {
        assert!(r.is_banned(banned), "expected {banned} banned in Commander");
    }
    assert!(!r.is_banned("Sol Ring"));
}

#[test]
fn test_03_valid_commander_deck_passes_and_invalid_size_caught() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));

    let ok = validate_deck_against_ruleset(&valid_commander_deck(), &ruleset, &catalog);
    assert!(
        ok.is_legal,
        "deck_issues={:?}, card_issues={:?}",
        ok.deck_issues, ok.card_issues
    );
    assert_eq!(ok.commander_identity, ci(&[Color::Blue]));
    assert_eq!(ok.mainboard_count, 99);
    assert_eq!(ok.commander_count, 1);

    let mut small = valid_commander_deck();
    small.deck.last_mut().expect("islands").quantity = 90;
    let rep_small = validate_deck_against_ruleset(&small, &ruleset, &catalog);
    assert!(!rep_small.is_legal);
    assert!(
        rep_small
            .deck_issues
            .contains(&DeckIssue::DeckSizeTooSmall {
                min: 100,
                actual: 97,
            })
    );

    let mut large = valid_commander_deck();
    large.deck.last_mut().expect("islands").quantity = 95;
    let rep_large = validate_deck_against_ruleset(&large, &ruleset, &catalog);
    assert!(!rep_large.is_legal);
    assert!(
        rep_large
            .deck_issues
            .contains(&DeckIssue::DeckSizeTooLarge {
                max: 100,
                actual: 102,
            })
    );
}

#[test]
fn test_04_commander_color_identity_and_singleton_violations() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));

    let mut deck = valid_commander_deck();
    deck.deck.push(DeckEntry::new(1, "Lightning Bolt"));
    deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    deck.deck[6].quantity = 91;

    let report = validate_deck_against_ruleset(&deck, &ruleset, &catalog);
    assert!(!report.is_legal);
    assert!(report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::ColorIdentityViolation { card_name, .. } if card_name == "Lightning Bolt"
    )));
    assert!(report.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::CopyLimitExceeded {
            card_name,
            max_copies: 1,
            actual_copies: 2,
        } if card_name == "Sol Ring"
    )));
}

#[test]
fn test_05_commander_missing_and_ineligible_commander() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));

    let mut no_cmd = DeckList::new();
    no_cmd.deck.push(DeckEntry::new(100, "Island"));
    let rep = validate_deck_against_ruleset(&no_cmd, &ruleset, &catalog);
    assert!(!rep.is_legal);
    assert!(rep.deck_issues.contains(&DeckIssue::MissingCommander));

    let mut non_leg = DeckList::new();
    non_leg.commander.push(DeckEntry::new(1, "Sol Ring"));
    non_leg.deck.push(DeckEntry::new(99, "Island"));
    let rep2 = validate_deck_against_ruleset(&non_leg, &ruleset, &catalog);
    assert!(!rep2.is_legal);
    assert!(rep2.deck_issues.iter().any(|i| matches!(
        i,
        DeckIssue::IneligibleCommander { card_name, .. } if card_name == "Sol Ring"
    )));
}

#[test]
fn test_06_standard_and_pioneer_60_card_constructed_rules() {
    let catalog = default_extended_catalog();
    for format in [FormatId::Standard, FormatId::Pioneer] {
        let ruleset = EffectiveRuleset::from_base(builtin_ruleset(format));
        assert_eq!(ruleset.ruleset.starting_life, 20);
        assert_eq!(ruleset.ruleset.deck_size.min_deck_size, 60);
        assert_eq!(ruleset.ruleset.deck_size.max_sideboard_size, Some(15));
        assert_eq!(ruleset.ruleset.deck_size.copy_limit, Some(4));

        let deck = parse_decklist(
            "Deck\n4 Lightning Bolt\n4 Llanowar Elves\n52 Mountain\n\nSideboard\n4 Counterspell\n11 Island\n",
        )
        .expect("parse");
        let rep = validate_deck_against_ruleset(&deck, &ruleset, &catalog);
        assert!(rep.is_legal, "{format}: {:?}", rep.card_issues);

        let too_many_sb =
            parse_decklist("Deck\n60 Mountain\n\nSideboard\n16 Island\n").expect("parse");
        let rep_sb = validate_deck_against_ruleset(&too_many_sb, &ruleset, &catalog);
        assert!(rep_sb.deck_issues.contains(&DeckIssue::SideboardTooLarge {
            max: 15,
            actual: 16,
        }));
    }
}

#[test]
fn test_07_modern_banlist_rejects_oko_hogaak_nadu() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Modern));
    for card in [
        "Oko, Thief of Crowns",
        "Hogaak, Arisen Necropolis",
        "Nadu, Winged Wisdom",
    ] {
        let check = is_card_legal_in_ruleset(card, ColorIdentity::EMPTY, &ruleset, &catalog);
        assert!(!check.is_legal);
        assert_eq!(check.status, CardLegalityStatus::Banned);
    }
    let bolt = is_card_legal_in_ruleset("Lightning Bolt", ColorIdentity::EMPTY, &ruleset, &catalog);
    assert!(bolt.is_legal);
    assert_eq!(bolt.max_copies, Some(4));
}

#[test]
fn test_08_legacy_banlist_rejects_power_and_sol_ring() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Legacy));
    for banned in [
        "Black Lotus",
        "Mox Sapphire",
        "Sol Ring",
        "Mana Crypt",
        "Oko, Thief of Crowns",
    ] {
        let check = is_card_legal_in_ruleset(banned, ColorIdentity::EMPTY, &ruleset, &catalog);
        assert!(!check.is_legal, "{banned} should be banned in Legacy");
        assert_eq!(check.status, CardLegalityStatus::Banned);
    }
    let brainstorm =
        is_card_legal_in_ruleset("Brainstorm", ColorIdentity::EMPTY, &ruleset, &catalog);
    assert!(brainstorm.is_legal);
    assert_eq!(brainstorm.max_copies, Some(4));
}

#[test]
fn test_09_vintage_restricted_list_allows_one_and_rejects_two() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Vintage));

    for restricted in [
        "Black Lotus",
        "Mox Pearl",
        "Mox Sapphire",
        "Mox Jet",
        "Mox Ruby",
        "Mox Emerald",
        "Ancestral Recall",
        "Time Walk",
        "Sol Ring",
    ] {
        let check = is_card_legal_in_ruleset(restricted, ColorIdentity::EMPTY, &ruleset, &catalog);
        assert!(
            check.is_legal,
            "{restricted} should be 1-of legal in Vintage"
        );
        assert_eq!(check.status, CardLegalityStatus::Restricted);
        assert_eq!(check.max_copies, Some(1));
    }

    let legal_deck = parse_decklist(
        "Deck\n1 Black Lotus\n1 Ancestral Recall\n1 Time Walk\n1 Sol Ring\n1 Mox Sapphire\n4 Lightning Bolt\n51 Island\n",
    )
    .expect("parse");
    let ok = validate_deck_against_ruleset(&legal_deck, &ruleset, &catalog);
    assert!(
        ok.is_legal,
        "deck={:?}, card={:?}",
        ok.deck_issues, ok.card_issues
    );

    let illegal_deck =
        parse_decklist("Deck\n2 Black Lotus\n2 Sol Ring\n56 Island\n").expect("parse");
    let bad = validate_deck_against_ruleset(&illegal_deck, &ruleset, &catalog);
    assert!(!bad.is_legal);
    assert!(bad.card_issues.contains(&CardIssue::RestrictedExceeded {
        card_name: "Black Lotus".to_owned(),
        actual_copies: 2,
        house_rule: false,
    }));
    assert!(bad.card_issues.contains(&CardIssue::RestrictedExceeded {
        card_name: "Sol Ring".to_owned(),
        actual_copies: 2,
        house_rule: false,
    }));
}

#[test]
fn test_10_pauper_enforces_commons_only_rarity() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Pauper));
    assert_eq!(
        ruleset.ruleset.rarity_restriction,
        RarityRestriction::CommonsOnly
    );

    let valid = parse_decklist(
        "Deck\n4 Lightning Bolt\n4 Counterspell\n4 Brainstorm\n4 Llanowar Elves\n44 Mountain\n",
    )
    .expect("parse");
    let ok = validate_deck_against_ruleset(&valid, &ruleset, &catalog);
    assert!(ok.is_legal, "issues: {:?}", ok.card_issues);

    let mut invalid = valid;
    invalid.deck.push(DeckEntry::new(1, "Swords to Plowshares")); // Uncommon
    invalid.deck.push(DeckEntry::new(1, "Tarmogoyf")); // Mythic
    let bad = validate_deck_against_ruleset(&invalid, &ruleset, &catalog);
    assert!(!bad.is_legal);
    assert!(bad.card_issues.contains(&CardIssue::RarityDisallowed {
        card_name: "Swords to Plowshares".to_owned(),
        rarity: Rarity::Uncommon,
    }));
    assert!(bad.card_issues.contains(&CardIssue::RarityDisallowed {
        card_name: "Tarmogoyf".to_owned(),
        rarity: Rarity::Mythic,
    }));
}

#[test]
fn test_11_oathbreaker_requires_planeswalker_and_signature_spell() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Oathbreaker));
    assert_eq!(ruleset.ruleset.starting_life, 20);
    assert_eq!(ruleset.ruleset.deck_size.min_deck_size, 60);
    assert_eq!(ruleset.ruleset.deck_size.max_deck_size, Some(60));

    // Signature spell in companion section.
    let mut valid = DeckList::new();
    valid
        .commander
        .push(DeckEntry::new(1, "Jace, the Mind Sculptor"));
    valid.companion.push(DeckEntry::new(1, "Brainstorm"));
    valid.deck.push(DeckEntry::new(1, "Counterspell"));
    valid.deck.push(DeckEntry::new(57, "Island"));
    let ok = validate_deck_against_ruleset(&valid, &ruleset, &catalog);
    assert!(
        ok.is_legal,
        "deck={:?}, card={:?}",
        ok.deck_issues, ok.card_issues
    );

    // Signature spell as 2nd entry in commander section also works.
    let mut valid_alt = DeckList::new();
    valid_alt
        .commander
        .push(DeckEntry::new(1, "Jace, the Mind Sculptor"));
    valid_alt.commander.push(DeckEntry::new(1, "Brainstorm"));
    valid_alt.deck.push(DeckEntry::new(58, "Island"));
    let ok_alt = validate_deck_against_ruleset(&valid_alt, &ruleset, &catalog);
    assert!(
        ok_alt.is_legal,
        "deck={:?}, card={:?}",
        ok_alt.deck_issues, ok_alt.card_issues
    );

    // Off-color signature spell rejected.
    let mut off_color_sig = DeckList::new();
    off_color_sig
        .commander
        .push(DeckEntry::new(1, "Jace, the Mind Sculptor"));
    off_color_sig
        .commander
        .push(DeckEntry::new(1, "Lightning Bolt"));
    off_color_sig.deck.push(DeckEntry::new(58, "Island"));
    let bad_ci = validate_deck_against_ruleset(&off_color_sig, &ruleset, &catalog);
    assert!(!bad_ci.is_legal);
    assert!(bad_ci.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::ColorIdentityViolation { card_name, .. } if card_name == "Lightning Bolt"
    )));

    // Missing signature spell + non-planeswalker commander caught.
    let mut bad = DeckList::new();
    bad.commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    bad.deck.push(DeckEntry::new(59, "Island"));
    let rep = validate_deck_against_ruleset(&bad, &ruleset, &catalog);
    assert!(!rep.is_legal);
    assert!(rep.deck_issues.contains(&DeckIssue::MissingSignatureSpell));
    assert!(rep.deck_issues.iter().any(|i| matches!(
        i,
        DeckIssue::IneligibleCommander { card_name, .. } if card_name == "Urza, Lord High Artificer"
    )));
}

#[test]
fn test_12_brawl_allows_legendary_creature_or_planeswalker_at_60_cards_25_life() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Brawl));
    assert_eq!(ruleset.ruleset.starting_life, 25);
    assert_eq!(ruleset.ruleset.deck_size.min_deck_size, 60);
    assert_eq!(ruleset.ruleset.deck_size.max_deck_size, Some(60));

    let mut pw_deck = DeckList::new();
    pw_deck
        .commander
        .push(DeckEntry::new(1, "Liliana of the Veil"));
    pw_deck.deck.push(DeckEntry::new(1, "Dark Ritual"));
    pw_deck.deck.push(DeckEntry::new(58, "Swamp"));
    assert!(validate_deck_against_ruleset(&pw_deck, &ruleset, &catalog).is_legal);

    let mut cr_deck = DeckList::new();
    cr_deck
        .commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    cr_deck.deck.push(DeckEntry::new(59, "Island"));
    assert!(validate_deck_against_ruleset(&cr_deck, &ruleset, &catalog).is_legal);
}

#[test]
fn test_13_tiny_leaders_enforces_50_cards_and_mv_cap_of_3() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::TinyLeaders));
    assert_eq!(ruleset.ruleset.starting_life, 25);
    assert_eq!(ruleset.ruleset.deck_size.min_deck_size, 50);
    assert_eq!(ruleset.ruleset.deck_size.max_deck_size, Some(50));
    assert_eq!(ruleset.ruleset.deck_size.max_mana_value, Some(3));

    let mut valid = DeckList::new();
    valid
        .commander
        .push(DeckEntry::new(1, "Tetsuko Umezawa, Fugitive")); // MV 2
    valid.deck.push(DeckEntry::new(1, "Counterspell")); // MV 2
    valid.deck.push(DeckEntry::new(1, "Rhystic Study")); // MV 3
    valid.deck.push(DeckEntry::new(47, "Island"));
    let ok = validate_deck_against_ruleset(&valid, &ruleset, &catalog);
    assert!(
        ok.is_legal,
        "deck={:?}, card={:?}",
        ok.deck_issues, ok.card_issues
    );

    // Commander with MV 4 exceeds cap.
    let mut bad_cmd = DeckList::new();
    bad_cmd
        .commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer")); // MV 4
    bad_cmd.deck.push(DeckEntry::new(49, "Island"));
    let rep_bad = validate_deck_against_ruleset(&bad_cmd, &ruleset, &catalog);
    assert!(!rep_bad.is_legal);
    assert!(
        rep_bad
            .deck_issues
            .contains(&DeckIssue::ManaValueCapExceeded {
                max_mv: 3,
                card_name: "Urza, Lord High Artificer".to_owned(),
                actual_mv: 4,
            })
    );

    let check =
        is_card_legal_in_ruleset("Colossal Dreadmaw", ci(&[Color::Green]), &ruleset, &catalog);
    assert_eq!(check.status, CardLegalityStatus::ManaValueCapExceeded);
}

#[test]
fn test_14_pauper_commander_allows_uncommon_commander_and_commons_only_99() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::PauperCommander));
    assert_eq!(ruleset.ruleset.deck_size.min_deck_size, 100);
    assert_eq!(
        ruleset.ruleset.rarity_restriction,
        RarityRestriction::CommonsOnly
    );

    let mut valid = DeckList::new();
    valid
        .commander
        .push(DeckEntry::new(1, "Syr Konrad, the Grim")); // Uncommon legendary creature
    valid.deck.push(DeckEntry::new(1, "Dark Ritual")); // Common
    valid
        .deck
        .push(DeckEntry::new(1, "Gray Merchant of Asphodel")); // Common
    valid.deck.push(DeckEntry::new(97, "Swamp"));
    let ok = validate_deck_against_ruleset(&valid, &ruleset, &catalog);
    assert!(
        ok.is_legal,
        "deck={:?}, card={:?}",
        ok.deck_issues, ok.card_issues
    );

    // Non-uncommon commander (Mythic) rejected.
    let mut bad_cmd = valid.clone();
    bad_cmd.commander[0] = DeckEntry::new(1, "Atraxa, Praetors' Voice");
    let rep_cmd = validate_deck_against_ruleset(&bad_cmd, &ruleset, &catalog);
    assert!(!rep_cmd.is_legal);
    assert!(rep_cmd.deck_issues.iter().any(|i| matches!(
        i,
        DeckIssue::IneligibleCommander { card_name, .. } if card_name == "Atraxa, Praetors' Voice"
    )));

    // Rare card in the 99 rejected.
    let mut bad_99 = valid;
    bad_99.deck.push(DeckEntry::new(1, "Sol Ring")); // Uncommon in 99!
    bad_99.deck.last_mut().expect("sol ring");
    bad_99.deck[2].quantity = 96;
    let rep_99 = validate_deck_against_ruleset(&bad_99, &ruleset, &catalog);
    assert!(!rep_99.is_legal);
    assert!(rep_99.card_issues.contains(&CardIssue::RarityDisallowed {
        card_name: "Sol Ring".to_owned(),
        rarity: Rarity::Uncommon,
    }));
}

#[test]
fn test_15_hsr_planar_commander_uses_commander_rules_with_planar_flavor() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::HsrPlanarCommander));
    assert!(ruleset.ruleset.commander.is_hsr_planar());
    assert_eq!(ruleset.ruleset.starting_life, 40);
    assert_eq!(ruleset.ruleset.deck_size.min_deck_size, 100);
    assert!(ruleset.ruleset.is_banned("Mana Crypt"));

    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Stelle, Trailblazer of Destruction"));
    deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    deck.deck.push(DeckEntry::new(98, "Wastes"));
    let rep = validate_deck_against_ruleset(&deck, &ruleset, &catalog);
    assert!(
        rep.is_legal,
        "deck={:?}, card={:?}",
        rep.deck_issues, rep.card_issues
    );
}

#[test]
fn test_16_sandbox_allows_anything_without_caps_or_banlist() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Sandbox));
    assert!(ruleset.ruleset.banned_cards.is_empty());
    assert!(ruleset.ruleset.deck_size.copy_limit.is_none());
    assert!(
        !ruleset
            .ruleset
            .commander
            .color_identity
            .enforce_color_identity
    );

    let deck = parse_decklist(
        "Commander\n1 Sol Ring\n\nDeck\n10 Black Lotus\n5 Ancestral Recall\n5 Emrakul, the Aeons Torn\n",
    )
    .expect("parse");
    let rep = validate_deck_against_ruleset(&deck, &ruleset, &catalog);
    assert!(
        rep.is_legal,
        "deck={:?}, card={:?}",
        rep.deck_issues, rep.card_issues
    );
}

#[test]
fn test_17_lobby_admin_unbans_mana_crypt_and_black_lotus_with_badges() {
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Commander);
    let mut unbanned = BTreeSet::new();
    unbanned.insert("Mana Crypt".to_owned());
    unbanned.insert("Black Lotus".to_owned());

    let override_cfg = LobbyRulesetOverride {
        unbanned_cards: unbanned,
        ..LobbyRulesetOverride::default()
    };
    let effective = apply_ruleset_override(&base, &override_cfg, 0, 0).expect("admin ok");
    assert!(effective.has_rule0_overrides());

    let crypt = is_card_legal_in_ruleset("Mana Crypt", ci(&[Color::Blue]), &effective, &catalog);
    assert!(crypt.is_legal);
    assert_eq!(crypt.rule0_badge, CardRule0Badge::UnbannedByRule0);

    let lotus = is_card_legal_in_ruleset("black lotus", ci(&[Color::Blue]), &effective, &catalog);
    assert!(lotus.is_legal);
    assert_eq!(lotus.rule0_badge, CardRule0Badge::UnbannedByRule0);

    let mut deck = valid_commander_deck();
    deck.deck.push(DeckEntry::new(1, "Mana Crypt"));
    deck.deck.push(DeckEntry::new(1, "Black Lotus"));
    deck.deck[6].quantity = 91;
    let rep = validate_deck_against_ruleset(&deck, &effective, &catalog);
    assert!(
        rep.is_legal,
        "deck={:?}, card={:?}",
        rep.deck_issues, rep.card_issues
    );
    assert!(rep.rule0_unbanned_hits.contains(&"Mana Crypt".to_owned()));
    assert!(rep.rule0_unbanned_hits.contains(&"Black Lotus".to_owned()));
}

#[test]
fn test_18_lobby_admin_house_ban_sol_ring_overrides_unban_and_disable_banlist() {
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Commander);

    let mut unbanned = BTreeSet::new();
    unbanned.insert("Sol Ring".to_owned());
    let mut house_banned = BTreeSet::new();
    house_banned.insert("Sol Ring".to_owned());

    let override_cfg = LobbyRulesetOverride {
        disable_banlist: true,
        unbanned_cards: unbanned,
        house_banned_cards: house_banned,
        ..LobbyRulesetOverride::default()
    };
    let effective = apply_ruleset_override(&base, &override_cfg, 2, 2).expect("admin seat 2");

    // House ban takes fail-closed precedence over disable_banlist + unbanned_cards.
    let sol = is_card_legal_in_ruleset("Sol Ring", ci(&[Color::Blue]), &effective, &catalog);
    assert!(!sol.is_legal);
    assert_eq!(sol.status, CardLegalityStatus::HouseBanned);
    assert_eq!(sol.rule0_badge, CardRule0Badge::HouseBanned);

    // Other base-banned cards become legal under disable_banlist.
    let crypt = is_card_legal_in_ruleset("Mana Crypt", ci(&[Color::Blue]), &effective, &catalog);
    assert!(crypt.is_legal);
    assert_eq!(crypt.rule0_badge, CardRule0Badge::BanlistDisabled);

    let rep = validate_deck_against_ruleset(&valid_commander_deck(), &effective, &catalog);
    assert!(!rep.is_legal);
    assert!(rep.card_issues.contains(&CardIssue::HouseBanned {
        card_name: "Sol Ring".to_owned(),
    }));
    assert!(rep.rule0_house_banned_hits.contains(&"Sol Ring".to_owned()));
}

#[test]
fn test_19_lobby_admin_disables_color_identity_and_allows_off_color_cards() {
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Commander);
    let override_cfg = LobbyRulesetOverride {
        enforce_color_identity: Some(false),
        ..LobbyRulesetOverride::default()
    };
    let effective = apply_ruleset_override(&base, &override_cfg, 0, 0).expect("admin ok");
    assert!(
        effective
            .rule0_diffs
            .iter()
            .any(|d| d.summary == "Color identity: OFF")
    );

    let mut deck = valid_commander_deck();
    deck.deck.push(DeckEntry::new(1, "Lightning Bolt"));
    deck.deck[6].quantity = 92;
    let rep = validate_deck_against_ruleset(&deck, &effective, &catalog);
    assert!(
        rep.is_legal,
        "deck={:?}, card={:?}",
        rep.deck_issues, rep.card_issues
    );
    assert!(
        rep.rule0_relaxed_hits
            .contains(&"Lightning Bolt".to_owned())
    );
}

#[test]
fn test_20_hybrid_counts_as_either_color_rule0_override() {
    let catalog = default_extended_catalog();
    let base = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));
    let mono_green = ci(&[Color::Green]);

    // Strict Commander rejects Kitchen Finks (G/W) in mono-Green.
    let strict = is_card_legal_in_ruleset("Kitchen Finks", mono_green, &base, &catalog);
    assert!(!strict.is_legal);
    assert_eq!(strict.status, CardLegalityStatus::ColorIdentityViolation);

    // Hybrid Rule-0 allows Kitchen Finks in mono-Green, still rejects Ashiok (U/B).
    let override_cfg = LobbyRulesetOverride {
        hybrid_counts_as_either_color: Some(true),
        ..LobbyRulesetOverride::default()
    };
    let relaxed = apply_ruleset_override(&base.ruleset, &override_cfg, 0, 0).expect("admin ok");
    let finks = is_card_legal_in_ruleset("Kitchen Finks", mono_green, &relaxed, &catalog);
    assert!(finks.is_legal);
    assert_eq!(finks.rule0_badge, CardRule0Badge::HybridRelaxed);

    let ashiok = is_card_legal_in_ruleset("Ashiok, Dream Render", mono_green, &relaxed, &catalog);
    assert!(!ashiok.is_legal);
    assert_eq!(ashiok.status, CardLegalityStatus::ColorIdentityViolation);
}

#[test]
fn test_21_non_admin_mutation_rejected_fail_closed() {
    let base = builtin_ruleset(FormatId::Commander);
    let override_cfg = LobbyRulesetOverride {
        disable_banlist: true,
        ..LobbyRulesetOverride::default()
    };
    let err = apply_ruleset_override(&base, &override_cfg, 0, 1).expect_err("must reject seat 1");
    assert_eq!(
        err,
        RulesetError::UnauthorizedAdmin {
            admin_seat: 0,
            actor_seat: 1,
        }
    );

    let err_range = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            min_deck_size_override: Some(120),
            max_deck_size_override: Some(100),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect_err("min > max");
    assert_eq!(
        err_range,
        RulesetError::InvalidDeckSizeRange { min: 120, max: 100 }
    );

    let err_life = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            starting_life_override: Some(0),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect_err("life must be positive");
    assert_eq!(err_life, RulesetError::NonPositiveStartingLife { life: 0 });
}

#[test]
fn test_22_rule0_diff_badges_and_starting_life_and_tax_overrides() {
    let base = builtin_ruleset(FormatId::Commander);
    let mut unbanned = BTreeSet::new();
    unbanned.insert("Mana Crypt".to_owned());
    let mut house_restricted = BTreeSet::new();
    house_restricted.insert("Rhystic Study".to_owned());

    let override_cfg = LobbyRulesetOverride {
        unbanned_cards: unbanned,
        house_restricted_cards: house_restricted,
        enforce_color_identity: Some(false),
        allow_planeswalker_commander: Some(true),
        allow_any_creature_commander: Some(true),
        starting_life_override: Some(60),
        free_commander_tax_override: Some(true),
        custom_label: Some("High-Power Pod".to_owned()),
        ..LobbyRulesetOverride::default()
    };

    let effective = apply_ruleset_override(&base, &override_cfg, 0, 0).expect("admin ok");
    let summaries: Vec<&str> = effective
        .rule0_diffs
        .iter()
        .map(|d| d.summary.as_str())
        .collect();
    assert!(summaries.contains(&"Unbanned: Mana Crypt"));
    assert!(summaries.contains(&"Color identity: OFF"));
    assert!(summaries.contains(&"Starting life: 40 -> 60"));
    assert!(summaries.contains(&"Commander tax: FREE"));
    assert!(summaries.contains(&"Planeswalker commanders: ON"));
    assert!(summaries.contains(&"Any-creature commanders: ON"));
    assert!(summaries.contains(&"Preset: High-Power Pod"));
    assert!(
        effective
            .rule0_diffs
            .iter()
            .any(|d| d.kind == Rule0DiffKind::CardHouseRestricted)
    );
}

#[test]
fn test_23_house_restricted_caps_constructed_card_at_one_copy() {
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Modern);
    let mut house_restricted = BTreeSet::new();
    house_restricted.insert("Lightning Bolt".to_owned());

    let effective = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            house_restricted_cards: house_restricted,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("admin ok");

    let two_bolts = parse_decklist("Deck\n2 Lightning Bolt\n58 Mountain\n").expect("parse");
    let bad = validate_deck_against_ruleset(&two_bolts, &effective, &catalog);
    assert!(!bad.is_legal);
    assert!(bad.card_issues.contains(&CardIssue::RestrictedExceeded {
        card_name: "Lightning Bolt".to_owned(),
        actual_copies: 2,
        house_rule: true,
    }));

    let one_bolt = parse_decklist("Deck\n1 Lightning Bolt\n59 Mountain\n").expect("parse");
    let ok = validate_deck_against_ruleset(&one_bolt, &effective, &catalog);
    assert!(ok.is_legal);
}

#[test]
fn test_24_deterministic_fnv1a_ruleset_hash() {
    let base = builtin_ruleset(FormatId::Commander);
    let base_eff_a = EffectiveRuleset::from_base(base.clone());
    let base_eff_b = EffectiveRuleset::from_base(base.clone());
    assert_eq!(
        base_eff_a.effective_ruleset_hash,
        base_eff_b.effective_ruleset_hash
    );

    let mut set_a = BTreeSet::new();
    set_a.insert("Mana Crypt".to_owned());
    set_a.insert("Black Lotus".to_owned());
    let mut set_b = BTreeSet::new();
    set_b.insert("black lotus".to_owned());
    set_b.insert("MANA CRYPT".to_owned());

    let eff_a = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            unbanned_cards: set_a,
            starting_life_override: Some(50),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("ok a");
    let eff_b = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            unbanned_cards: set_b,
            starting_life_override: Some(50),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("ok b");

    assert_eq!(eff_a.effective_ruleset_hash, eff_b.effective_ruleset_hash);
    assert_ne!(
        base_eff_a.effective_ruleset_hash,
        eff_a.effective_ruleset_hash
    );
}

#[test]
fn test_25_allow_planeswalker_and_any_creature_commander_overrides() {
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Commander);
    let effective = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            allow_planeswalker_commander: Some(true),
            allow_any_creature_commander: Some(true),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("admin ok");

    let mut pw = DeckList::new();
    pw.commander
        .push(DeckEntry::new(1, "Jace, the Mind Sculptor"));
    pw.deck.push(DeckEntry::new(99, "Island"));
    assert!(validate_deck_against_ruleset(&pw, &effective, &catalog).is_legal);

    let mut non_legend = DeckList::new();
    non_legend.commander.push(DeckEntry::new(1, "Serra Angel"));
    non_legend.deck.push(DeckEntry::new(99, "Plains"));
    assert!(validate_deck_against_ruleset(&non_legend, &effective, &catalog).is_legal);
}

#[test]
fn test_26_showcase_and_json_roundtrip_and_unknown_card_detection() {
    let showcase = run_format_ruleset_engine_showcase();
    assert_eq!(showcase.builtin_format_count, 13);
    assert!(showcase.extended_catalog_count > 50);
    assert!(!showcase.rule0_checks.mana_crypt_legal_before);
    assert!(showcase.rule0_checks.mana_crypt_legal_after);
    assert!(!showcase.rule0_checks.sol_ring_legal_after);
    assert!(showcase.sample_deck_legal);
    assert_ne!(showcase.base_commander_hash, showcase.rule0_commander_hash);

    let json = run_format_ruleset_engine_showcase_json();
    let decoded: serde_json::Value = serde_json::from_str(&json).expect("valid showcase json");
    assert_eq!(decoded["builtin_format_count"], 13);

    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Standard));
    let unknown = is_card_legal_in_ruleset(
        "Nonexistent Mystery Card",
        ColorIdentity::EMPTY,
        &ruleset,
        &catalog,
    );
    assert!(!unknown.is_legal);
    assert_eq!(unknown.status, CardLegalityStatus::UnknownCard);
}

#[test]
fn test_27_catalog_type_lines_and_rule0_diffs_are_ascii_only() {
    let catalog = default_extended_catalog();
    let catering = catalog
        .find_by_name("Catering Manager")
        .expect("Catering Manager must exist in extended catalog");
    assert!(
        catering.type_line.is_ascii(),
        "Catering Manager type_line must be ASCII: {:?}",
        catering.type_line
    );
    assert_eq!(catering.type_line, "Creature - Support");

    for entry in catalog.cards() {
        assert!(
            entry.type_line.is_ascii(),
            "type_line for `{}` must be ASCII: {:?}",
            entry.name,
            entry.type_line
        );
        assert!(
            entry.oracle_text.is_ascii(),
            "oracle_text for `{}` must be ASCII: {:?}",
            entry.name,
            entry.oracle_text
        );
        let display_name = ef_format_ruleset_engine::ascii_safe_display_text(&entry.name);
        assert!(
            display_name.is_ascii(),
            "ascii display name for `{}` must be ASCII: {:?}",
            entry.name,
            display_name
        );
    }

    // Preserve canonical lookup compatibility for xlu-002 (Dan Heng * Imbibitor Lunae).
    let dan_heng = catalog
        .find_by_name("Dan Heng \u{00B7} Imbibitor Lunae")
        .expect("canonical xlu-002 lookup must succeed");
    assert_eq!(dan_heng.id.as_str(), "xlu-002");
    assert_eq!(
        ef_format_ruleset_engine::ascii_safe_display_text(&dan_heng.name),
        "Dan Heng | Imbibitor Lunae"
    );

    for ruleset in ef_format_ruleset_engine::all_builtin_rulesets() {
        assert!(ruleset.display_name.is_ascii());
    }

    let base_cmd = builtin_ruleset(FormatId::Commander);
    let diffs_a = apply_ruleset_override(
        &base_cmd,
        &LobbyRulesetOverride {
            unlimited_copies: true,
            min_deck_size_override: Some(60),
            max_deck_size_override: Some(120),
            starting_life_override: Some(50),
            max_mana_value_override: Some(4),
            enforce_color_identity: Some(false),
            allow_planeswalker_commander: Some(true),
            allow_any_creature_commander: Some(true),
            free_commander_tax_override: Some(true),
            custom_label: Some("ASCII Pod".to_owned()),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("override A ok");
    for diff in &diffs_a.rule0_diffs {
        assert!(
            diff.summary.is_ascii(),
            "diff summary must be ASCII: {:?}",
            diff.summary
        );
    }

    let base_std = builtin_ruleset(FormatId::Standard);
    let diffs_b = apply_ruleset_override(
        &base_std,
        &LobbyRulesetOverride {
            copy_limit_override: Some(2),
            unlimited_deck_size: true,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("override B ok");
    for diff in &diffs_b.rule0_diffs {
        assert!(
            diff.summary.is_ascii(),
            "diff summary must be ASCII: {:?}",
            diff.summary
        );
    }

    let base_tl = builtin_ruleset(FormatId::TinyLeaders);
    let diffs_c = apply_ruleset_override(
        &base_tl,
        &LobbyRulesetOverride {
            unlimited_mana_value: true,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("override C ok");
    for diff in &diffs_c.rule0_diffs {
        assert!(
            diff.summary.is_ascii(),
            "diff summary must be ASCII: {:?}",
            diff.summary
        );
    }
}

#[test]
fn test_28_showcase_snapshot_is_deterministic_and_byte_identical() {
    let first_json = run_format_ruleset_engine_showcase_json();
    let second_json = run_format_ruleset_engine_showcase_json();
    assert_eq!(first_json, second_json);
    assert!(first_json.is_ascii(), "showcase JSON must be ASCII-only");

    const FORBIDDEN_TOKEN: &str = concat!("nihi", "lux");
    assert!(!first_json.to_ascii_lowercase().contains(FORBIDDEN_TOKEN));

    let decoded: ef_format_ruleset_engine::FormatRulesetEngineShowcase =
        serde_json::from_str(&first_json).expect("deserialize showcase");
    let reencoded = serde_json::to_string_pretty(&decoded).expect("re-serialize showcase");
    assert_eq!(reencoded, first_json);
}

#[test]
fn test_29_extended_catalog_preserves_non_zero_mana_values_for_reprints_and_hsr_spells() {
    let catalog = default_extended_catalog();
    for (name, expected_mv) in [
        ("A Moment of Quiet", 2),
        ("Abrade", 2),
        ("Acheron, Emanator of Nihility", 5),
        ("Aether Vial", 1),
        ("Aetherflux Reservoir", 4),
        ("Brainstorm", 1),
        ("Swords to Plowshares", 1),
        ("Lightning Bolt", 1),
        ("Counterspell", 2),
        ("Rhystic Study", 3),
    ] {
        let entry = catalog
            .find_by_name(name)
            .unwrap_or_else(|| panic!("missing catalog card {name}"));
        assert_eq!(
            entry.mana_value, expected_mv,
            "unexpected mana_value for {name} in default_extended_catalog"
        );
    }

    let nonland_zero_mv: Vec<&str> = catalog
        .cards()
        .iter()
        .filter(|c| !c.is_land() && c.mana_value == 0)
        .map(|c| c.name.as_str())
        .collect();
    // Only true 0-cost artifacts/spells (Moxen, Black Lotus, Mana Crypt, Jeweled Lotus) may be MV 0.
    for name in nonland_zero_mv {
        assert!(
            matches!(
                name,
                "Black Lotus"
                    | "Mox Pearl"
                    | "Mox Sapphire"
                    | "Mox Jet"
                    | "Mox Ruby"
                    | "Mox Emerald"
                    | "Mana Crypt"
                    | "Jeweled Lotus"
                    | "Chrome Mox"
                    | "Lotus Petal"
            ),
            "unexpected nonland MV 0 card in extended catalog: {name}"
        );
    }
}
