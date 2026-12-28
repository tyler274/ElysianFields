#![forbid(unsafe_code)]
//! Regression tests for format ruleset engine audit fixes.

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    FormatId, HouseOverrideEntry, HouseOverrideOp, LobbyRulesetOverride, Rule0AdminPreset,
    RulesetError, apply_ruleset_override, build_rule0_preset_diff, builtin_ruleset,
    default_extended_catalog, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};

#[test]
fn max_mana_value_override_rejects_excessive_values() {
    let base = builtin_ruleset(FormatId::Commander);
    let too_high = LobbyRulesetOverride {
        max_mana_value_override: Some(10_001),
        ..LobbyRulesetOverride::default()
    };
    assert!(matches!(
        apply_ruleset_override(&base, &too_high, 0, 0),
        Err(RulesetError::LimitExceeded { .. })
    ));

    let allowed = LobbyRulesetOverride {
        max_mana_value_override: Some(10_000),
        ..LobbyRulesetOverride::default()
    };
    let effective = apply_ruleset_override(&base, &allowed, 0, 0).expect("boundary allowed");
    assert_eq!(effective.ruleset.deck_size.max_mana_value, Some(10_000));
}

#[test]
fn compute_ruleset_hash_prevents_custom_label_delimiter_injection() {
    let base = builtin_ruleset(FormatId::Sandbox);
    let mut house_banned = BTreeSet::new();
    house_banned.insert("sol ring".to_owned());

    let forged_label = LobbyRulesetOverride {
        custom_label: Some("x|B:sol ring,|R:|U:|HB:sol ring,|HR:".to_owned()),
        ..LobbyRulesetOverride::default()
    };
    let real_ban = LobbyRulesetOverride {
        custom_label: Some("x".to_owned()),
        house_banned_cards: house_banned,
        ..LobbyRulesetOverride::default()
    };

    let eff_label = apply_ruleset_override(&base, &forged_label, 0, 0).expect("forged label");
    let eff_ban = apply_ruleset_override(&base, &real_ban, 0, 0).expect("real ban");
    assert_ne!(
        eff_label.effective_ruleset_hash,
        eff_ban.effective_ruleset_hash
    );

    // Distinct card-list delimiters must also produce distinct hashes.
    let mut set_a = BTreeSet::new();
    set_a.insert("a,b".to_owned());
    let mut set_b = BTreeSet::new();
    set_b.insert("a".to_owned());
    set_b.insert("b".to_owned());
    let eff_a = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            house_banned_cards: set_a,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("set_a");
    let eff_b = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            house_banned_cards: set_b,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("set_b");
    assert_ne!(eff_a.effective_ruleset_hash, eff_b.effective_ruleset_hash);
}

#[test]
fn rule0_preset_diff_hash_prevents_card_name_delimiter_injection() {
    let injected = vec![HouseOverrideEntry {
        card_name: "alpha|ban:sol ring".to_owned(),
        op: HouseOverrideOp::Ban,
    }];
    let separate = vec![
        HouseOverrideEntry {
            card_name: "alpha".to_owned(),
            op: HouseOverrideOp::Ban,
        },
        HouseOverrideEntry {
            card_name: "sol ring".to_owned(),
            op: HouseOverrideOp::Ban,
        },
    ];

    let report_injected =
        build_rule0_preset_diff(Rule0AdminPreset::ClassicCommander, &injected, &[], None)
            .expect("injected");
    let report_separate =
        build_rule0_preset_diff(Rule0AdminPreset::ClassicCommander, &separate, &[], None)
            .expect("separate");
    assert_ne!(
        report_injected.compatibility_hash_u64,
        report_separate.compatibility_hash_u64
    );
}

#[test]
fn validator_ignores_zero_quantity_entries_in_deck_and_oathbreaker_companion() {
    let catalog = default_extended_catalog();
    let commander_base = builtin_ruleset(FormatId::Commander);
    let commander_eff =
        apply_ruleset_override(&commander_base, &LobbyRulesetOverride::default(), 0, 0)
            .expect("commander ruleset");

    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    deck.commander.push(DeckEntry::new(0, "Black Lotus"));
    deck.deck.push(DeckEntry::new(0, "Time Walk"));
    deck.deck.push(DeckEntry::new(0, "Nonexistent Card"));
    deck.deck.push(DeckEntry::new(99, "Island"));
    let report = validate_deck_against_ruleset(&deck, &commander_eff, &catalog);
    assert!(
        report.is_legal,
        "issues: {:?} / {:?}",
        report.deck_issues, report.card_issues
    );
    assert!(report.card_issues.is_empty());
    assert!(report.deck_issues.is_empty());

    // Oathbreaker should ignore leading zero-quantity companion placeholders.
    let ob_base = builtin_ruleset(FormatId::Oathbreaker);
    let ob_eff = apply_ruleset_override(&ob_base, &LobbyRulesetOverride::default(), 0, 0)
        .expect("oathbreaker ruleset");
    let mut ob_deck = DeckList::new();
    ob_deck
        .commander
        .push(DeckEntry::new(1, "Jace, the Mind Sculptor"));
    ob_deck.companion.push(DeckEntry::new(0, "Black Lotus"));
    ob_deck.companion.push(DeckEntry::new(1, "Brainstorm"));
    ob_deck.deck.push(DeckEntry::new(58, "Island"));
    let ob_report = validate_deck_against_ruleset(&ob_deck, &ob_eff, &catalog);
    assert!(
        ob_report.is_legal,
        "oathbreaker issues: {:?} / {:?}",
        ob_report.deck_issues, ob_report.card_issues
    );
}
