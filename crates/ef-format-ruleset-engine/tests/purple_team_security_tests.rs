#![forbid(unsafe_code)]
//! Purple-team adversarial security & DoS regression tests for `ef-format-ruleset-engine`.

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    AnteRulesetMode, CardIssue, DeckIssue, DecklistVisibility, EffectiveRuleset,
    ForgedVariantPolicy, FormatId, LobbyRulesetOverride, Rule0DiffKind, RulesetError,
    apply_ruleset_override, builtin_ruleset, default_extended_catalog, normalize_card_name,
    validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};

#[test]
fn adversarial_u32_max_commander_quantity_fails_closed_in_constant_memory() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Commander));

    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(u32::MAX, "Urza, Lord High Artificer"));
    deck.deck.push(DeckEntry::new(99, "Island"));

    let report = validate_deck_against_ruleset(&deck, &ruleset, &catalog);
    assert!(!report.is_legal);
    assert!(report.deck_issues.iter().any(|issue| matches!(
        issue,
        DeckIssue::TooManyCommanders { max: 2, actual } if *actual == u32::MAX as usize
    )));
}

#[test]
fn normalize_card_name_blocks_whitespace_zero_width_and_bidi_bypasses() {
    assert_eq!(normalize_card_name("Black Lotus"), "black lotus");
    assert_eq!(normalize_card_name("  Black   Lotus\t"), "black lotus");
    assert_eq!(normalize_card_name("Black\u{200B}Lotus"), "blacklotus");
    assert_eq!(normalize_card_name("Black\u{200B} Lotus"), "black lotus");
    assert_eq!(
        normalize_card_name("Black\u{202E} Lotus\u{FEFF}"),
        "black lotus"
    );
    assert_eq!(normalize_card_name("Sol\u{00A0}\u{00A0}Ring"), "sol ring");

    // House ban with extra whitespace still overrides disable_banlist + unban.
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Commander);
    let mut unbanned = BTreeSet::new();
    unbanned.insert("Sol Ring".to_owned());
    let mut house_banned = BTreeSet::new();
    house_banned.insert("sol   ring".to_owned());
    let effective = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            disable_banlist: true,
            unbanned_cards: unbanned,
            house_banned_cards: house_banned,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("admin ok");

    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    deck.deck.push(DeckEntry::new(98, "Island"));
    let report = validate_deck_against_ruleset(&deck, &effective, &catalog);
    assert!(!report.is_legal);
    assert!(report.card_issues.contains(&CardIssue::HouseBanned {
        card_name: "Sol Ring".to_owned(),
    }));
}

#[test]
fn rule0_override_enforces_cardinality_numeric_and_character_bounds() {
    let base = builtin_ruleset(FormatId::Commander);

    // Oversized house banlist (>512 entries) rejected before O(N^2) blowup.
    let huge_bans: BTreeSet<String> = (0..513).map(|i| format!("Card {i}")).collect();
    assert!(matches!(
        apply_ruleset_override(
            &base,
            &LobbyRulesetOverride {
                house_banned_cards: huge_bans,
                ..LobbyRulesetOverride::default()
            },
            0,
            0,
        )
        .unwrap_err(),
        RulesetError::LimitExceeded { .. }
    ));

    // Extreme starting life, copy limit, deck size overrides rejected.
    for cfg in [
        LobbyRulesetOverride {
            starting_life_override: Some(10_001),
            ..LobbyRulesetOverride::default()
        },
        LobbyRulesetOverride {
            copy_limit_override: Some(10_001),
            ..LobbyRulesetOverride::default()
        },
        LobbyRulesetOverride {
            min_deck_size_override: Some(10_001),
            ..LobbyRulesetOverride::default()
        },
        LobbyRulesetOverride {
            max_deck_size_override: Some(10_001),
            ..LobbyRulesetOverride::default()
        },
        LobbyRulesetOverride {
            custom_label: Some("x".repeat(129)),
            ..LobbyRulesetOverride::default()
        },
        LobbyRulesetOverride {
            custom_label: Some("Pod\u{202E}Admin".to_owned()),
            ..LobbyRulesetOverride::default()
        },
        LobbyRulesetOverride {
            house_banned_cards: BTreeSet::from(["Bad\nCard".to_owned()]),
            ..LobbyRulesetOverride::default()
        },
    ] {
        assert!(
            matches!(
                apply_ruleset_override(&base, &cfg, 0, 0).unwrap_err(),
                RulesetError::LimitExceeded { .. }
            ),
            "expected LimitExceeded for {cfg:?}"
        );
    }

    // Valid near-limit 500-entry override + 500-card deck runs cleanly without quadratic stall.
    let big_bans: BTreeSet<String> = (0..500).map(|i| format!("HouseBanCard{i}")).collect();
    let eff = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            house_banned_cards: big_bans,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("500 entries allowed");

    let mut big_deck = DeckList::new();
    big_deck
        .commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    for i in 0..500 {
        big_deck
            .deck
            .push(DeckEntry::new(1, format!("UnknownCard{i}")));
    }
    let report = validate_deck_against_ruleset(&big_deck, &eff, &default_extended_catalog());
    assert!(!report.is_legal);

    // Non-admin escalation rejected for every non-admin seat.
    for actor in [1u8, 2, 3] {
        assert_eq!(
            apply_ruleset_override(&base, &LobbyRulesetOverride::default(), 0, actor).unwrap_err(),
            RulesetError::UnauthorizedAdmin {
                admin_seat: 0,
                actor_seat: actor,
            }
        );
    }
}

#[test]
fn oathbreaker_rejects_extra_signature_spells_and_companion_overflow() {
    let catalog = default_extended_catalog();
    let ruleset = EffectiveRuleset::from_base(builtin_ruleset(FormatId::Oathbreaker));

    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Jace, the Mind Sculptor"));
    deck.companion.push(DeckEntry::new(1, "Brainstorm"));
    deck.companion.push(DeckEntry::new(1, "Counterspell"));
    deck.deck.push(DeckEntry::new(57, "Island"));

    let report = validate_deck_against_ruleset(&deck, &ruleset, &catalog);
    assert!(!report.is_legal);
    assert!(
        report
            .deck_issues
            .contains(&DeckIssue::TooManyCommanders { max: 1, actual: 2 })
    );

    // Companion quantity overflow saturates safely.
    let mut overflow_deck = DeckList::new();
    overflow_deck
        .commander
        .push(DeckEntry::new(1, "Jace, the Mind Sculptor"));
    overflow_deck
        .companion
        .push(DeckEntry::new(u32::MAX, "Brainstorm"));
    overflow_deck
        .companion
        .push(DeckEntry::new(u32::MAX, "Counterspell"));
    let overflow_report = validate_deck_against_ruleset(&overflow_deck, &ruleset, &catalog);
    assert!(!overflow_report.is_legal);
    assert_eq!(
        overflow_report.companion_count,
        (u32::MAX as usize).saturating_add(u32::MAX as usize)
    );
}

#[test]
fn decklist_visibility_defaults_closed_hashes_and_requires_admin() {
    let base = builtin_ruleset(FormatId::Commander);
    let closed_eff = EffectiveRuleset::from_base(base.clone());
    assert_eq!(closed_eff.decklist_visibility, DecklistVisibility::Closed);
    assert!(!closed_eff.allows_peer_decklist_inspection());
    assert!(!closed_eff.has_rule0_overrides());

    let open_cfg = LobbyRulesetOverride {
        decklist_visibility: Some(DecklistVisibility::Open),
        ..LobbyRulesetOverride::default()
    };
    let open_eff = apply_ruleset_override(&base, &open_cfg, 0, 0).expect("admin toggle ok");
    assert_eq!(open_eff.decklist_visibility, DecklistVisibility::Open);
    assert!(open_eff.allows_peer_decklist_inspection());
    assert_ne!(
        closed_eff.effective_ruleset_hash,
        open_eff.effective_ruleset_hash
    );
    assert!(
        open_eff
            .rule0_diffs
            .iter()
            .any(|d| d.kind == Rule0DiffKind::DecklistVisibilityChanged)
    );

    // Non-admin seat cannot force open decklists.
    assert_eq!(
        apply_ruleset_override(&base, &open_cfg, 0, 1).unwrap_err(),
        RulesetError::UnauthorizedAdmin {
            admin_seat: 0,
            actor_seat: 1,
        }
    );

    // Serde round-trip uses snake_case and missing field defaults closed (fail-closed).
    assert_eq!(
        serde_json::to_string(&DecklistVisibility::Closed).expect("closed json"),
        "\"closed\""
    );
    assert_eq!(
        serde_json::to_string(&DecklistVisibility::Open).expect("open json"),
        "\"open\""
    );
    let mut legacy_json = serde_json::to_value(&open_eff).expect("effective json");
    legacy_json
        .as_object_mut()
        .expect("object")
        .remove("decklist_visibility");
    let decoded: EffectiveRuleset = serde_json::from_value(legacy_json).expect("decode legacy");
    assert_eq!(decoded.decklist_visibility, DecklistVisibility::Closed);
    assert!(!decoded.allows_peer_decklist_inspection());
}

#[test]
fn ante_mode_and_forged_policy_default_safe_hash_and_require_admin() {
    let base = builtin_ruleset(FormatId::Commander);
    let default_eff = EffectiveRuleset::from_base(base.clone());
    assert_eq!(default_eff.ante_mode, AnteRulesetMode::Disabled);
    assert!(!default_eff.is_ante_enabled());
    assert_eq!(
        default_eff.forged_variant_policy,
        ForgedVariantPolicy::TournamentNormalized
    );
    assert!(!default_eff.allows_forged_variants());
    assert_eq!(default_eff.decklist_visibility, DecklistVisibility::Closed);
    assert!(!default_eff.has_rule0_overrides());

    let ante_cfg = LobbyRulesetOverride {
        ante_mode: Some(AnteRulesetMode::EnabledUnanimousOnly),
        ..LobbyRulesetOverride::default()
    };
    let ante_eff = apply_ruleset_override(&base, &ante_cfg, 0, 0).expect("admin ante toggle");
    assert!(ante_eff.is_ante_enabled());
    assert_eq!(
        ante_eff.forged_variant_policy,
        ForgedVariantPolicy::TournamentNormalized
    );
    assert_eq!(ante_eff.decklist_visibility, DecklistVisibility::Closed);
    assert_ne!(
        default_eff.effective_ruleset_hash,
        ante_eff.effective_ruleset_hash
    );
    assert!(
        ante_eff
            .rule0_diffs
            .iter()
            .any(|d| d.kind == Rule0DiffKind::AnteModeChanged)
    );

    let forged_cfg = LobbyRulesetOverride {
        forged_variant_policy: Some(ForgedVariantPolicy::ForgedEnabled),
        ..LobbyRulesetOverride::default()
    };
    let forged_eff = apply_ruleset_override(&base, &forged_cfg, 0, 0).expect("admin forged toggle");
    assert!(!forged_eff.is_ante_enabled());
    assert!(forged_eff.allows_forged_variants());
    assert_eq!(forged_eff.decklist_visibility, DecklistVisibility::Closed);
    assert_ne!(
        default_eff.effective_ruleset_hash,
        forged_eff.effective_ruleset_hash
    );
    assert_ne!(
        ante_eff.effective_ruleset_hash,
        forged_eff.effective_ruleset_hash
    );
    assert!(
        forged_eff
            .rule0_diffs
            .iter()
            .any(|d| d.kind == Rule0DiffKind::ForgedVariantPolicyChanged)
    );

    // Non-admin seat cannot enable ante or forged variants.
    assert_eq!(
        apply_ruleset_override(&base, &ante_cfg, 0, 1).unwrap_err(),
        RulesetError::UnauthorizedAdmin {
            admin_seat: 0,
            actor_seat: 1,
        }
    );
    assert_eq!(
        apply_ruleset_override(&base, &forged_cfg, 0, 2).unwrap_err(),
        RulesetError::UnauthorizedAdmin {
            admin_seat: 0,
            actor_seat: 2,
        }
    );

    // Missing JSON fields fail closed to Disabled + TournamentNormalized + Closed.
    let mut legacy_json = serde_json::to_value(&forged_eff).expect("effective json");
    let obj = legacy_json.as_object_mut().expect("object");
    obj.remove("ante_mode");
    obj.remove("forged_variant_policy");
    obj.remove("decklist_visibility");
    let decoded: EffectiveRuleset = serde_json::from_value(legacy_json).expect("decode legacy");
    assert_eq!(decoded.ante_mode, AnteRulesetMode::Disabled);
    assert_eq!(
        decoded.forged_variant_policy,
        ForgedVariantPolicy::TournamentNormalized
    );
    assert_eq!(decoded.decklist_visibility, DecklistVisibility::Closed);
}
