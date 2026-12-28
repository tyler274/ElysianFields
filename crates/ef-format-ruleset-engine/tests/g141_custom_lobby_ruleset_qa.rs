#![forbid(unsafe_code)]
//! Comprehensive QA tests for custom lobby rulesets, Rule-0 overrides,
//! visibility/ante/forged policies, color identity, copy limits, and bounds.

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    AnteRulesetMode, BanlistOverrideDecision, COMMANDER_EXACT_DECK_SIZE, CardIssue,
    CardLegalityStatus, CardRule0Badge, CommanderDeckCardEntry, CommanderValidationError,
    DeckIssue, DecklistVisibility, EffectiveRuleset, ForgedVariantPolicy, FormatId,
    LobbyRulesetOverride, Rule0DiffKind, Rule0ParityError, RulesetError, SeatRulesetParityView,
    StarterFloorDecision, apply_ruleset_override, builtin_ruleset, canonicalize_rule0_overrides,
    compute_canonical_ruleset_parity_hash, default_extended_catalog,
    evaluate_card_banlist_override, evaluate_starter_floor_pure, is_card_legal_in_ruleset,
    validate_commander_100_singleton_and_ci, validate_deck_against_ruleset,
    verify_four_seat_ruleset_parity,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList};
use ef_mtg_rules::{Color, ColorIdentity};

fn set_of(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn admin_banlist_allow_ban_and_house_restricted_precedence() {
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Commander);
    let mono_u = ColorIdentity::from_color(Color::Blue);

    // Non-admin seat must fail closed.
    let unauth = LobbyRulesetOverride {
        disable_banlist: true,
        ..LobbyRulesetOverride::default()
    };
    assert_eq!(
        apply_ruleset_override(&base, &unauth, 0, 1),
        Err(RulesetError::UnauthorizedAdmin {
            admin_seat: 0,
            actor_seat: 1,
        })
    );

    // Explicit unban on Black Lotus; disable_banlist on; house-ban beats both.
    let ov = LobbyRulesetOverride {
        disable_banlist: true,
        unbanned_cards: set_of(&["Black Lotus"]),
        house_banned_cards: set_of(&["Sol Ring", "Black Lotus"]),
        house_restricted_cards: set_of(&["Counterspell"]),
        ..LobbyRulesetOverride::default()
    };
    let eff = apply_ruleset_override(&base, &ov, 0, 0).expect("admin override succeeds");
    assert!(eff.banlist_disabled);
    assert!(eff.has_rule0_overrides());
    assert!(
        eff.rule0_diffs
            .iter()
            .any(|d| d.kind == Rule0DiffKind::BanlistDisabled)
    );
    assert!(
        eff.rule0_diffs
            .iter()
            .any(|d| d.kind == Rule0DiffKind::CardHouseBanned)
    );
    assert!(
        eff.rule0_diffs
            .iter()
            .any(|d| d.kind == Rule0DiffKind::CardHouseRestricted)
    );

    let lotus = is_card_legal_in_ruleset("Black Lotus", mono_u, &eff, &catalog);
    assert!(!lotus.is_legal);
    assert_eq!(lotus.status, CardLegalityStatus::HouseBanned);
    assert_eq!(lotus.rule0_badge, CardRule0Badge::HouseBanned);
    assert_eq!(lotus.max_copies, Some(0));

    let sol_ring = is_card_legal_in_ruleset("Sol Ring", mono_u, &eff, &catalog);
    assert!(!sol_ring.is_legal);
    assert_eq!(sol_ring.status, CardLegalityStatus::HouseBanned);

    let cs = is_card_legal_in_ruleset("Counterspell", mono_u, &eff, &catalog);
    assert!(cs.is_legal);
    assert_eq!(cs.rule0_badge, CardRule0Badge::HouseRestricted);
    assert_eq!(cs.max_copies, Some(1));

    // Unbanning without house-ban exposes UnbannedByRule0 badge.
    let unban_only = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            unbanned_cards: set_of(&["Black Lotus"]),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("unban only");
    let lotus_ok = is_card_legal_in_ruleset("Black Lotus", mono_u, &unban_only, &catalog);
    assert!(lotus_ok.is_legal);
    assert_eq!(lotus_ok.rule0_badge, CardRule0Badge::UnbannedByRule0);

    // Pure BTreeSet override helper handles conflict fail-closed.
    let std_bans: BTreeSet<u32> = [10, 20].into_iter().collect();
    let allow: BTreeSet<u32> = [10, 30].into_iter().collect();
    let deny: BTreeSet<u32> = [30, 40].into_iter().collect();
    assert_eq!(
        evaluate_card_banlist_override(10, &std_bans, &allow, &deny),
        BanlistOverrideDecision::AllowedAdminOverride
    );
    assert_eq!(
        evaluate_card_banlist_override(20, &std_bans, &allow, &deny),
        BanlistOverrideDecision::BannedStandard
    );
    assert_eq!(
        evaluate_card_banlist_override(30, &std_bans, &allow, &deny),
        BanlistOverrideDecision::ConflictFailClosed
    );
    assert_eq!(
        evaluate_card_banlist_override(40, &std_bans, &allow, &deny),
        BanlistOverrideDecision::BannedAdminOverride
    );
    assert_eq!(
        evaluate_card_banlist_override(99, &std_bans, &allow, &deny),
        BanlistOverrideDecision::Legal
    );
}

#[test]
fn decklist_visibility_ante_and_forged_variant_policy_toggles() {
    let base = builtin_ruleset(FormatId::Commander);
    let default_eff = EffectiveRuleset::from_base(base.clone());
    assert_eq!(default_eff.decklist_visibility, DecklistVisibility::Closed);
    assert!(!default_eff.allows_peer_decklist_inspection());
    assert_eq!(default_eff.ante_mode, AnteRulesetMode::Disabled);
    assert!(!default_eff.is_ante_enabled());
    assert_eq!(
        default_eff.forged_variant_policy,
        ForgedVariantPolicy::TournamentNormalized
    );
    assert!(!default_eff.allows_forged_variants());

    let mut seen_hashes = BTreeSet::new();
    for vis in [DecklistVisibility::Closed, DecklistVisibility::Open] {
        for ante in [
            AnteRulesetMode::Disabled,
            AnteRulesetMode::EnabledUnanimousOnly,
        ] {
            for forged in [
                ForgedVariantPolicy::TournamentNormalized,
                ForgedVariantPolicy::ForgedEnabled,
            ] {
                let eff = apply_ruleset_override(
                    &base,
                    &LobbyRulesetOverride {
                        decklist_visibility: Some(vis),
                        ante_mode: Some(ante),
                        forged_variant_policy: Some(forged),
                        ..LobbyRulesetOverride::default()
                    },
                    0,
                    0,
                )
                .expect("policy toggle");
                assert_eq!(
                    eff.allows_peer_decklist_inspection(),
                    vis == DecklistVisibility::Open
                );
                assert_eq!(
                    eff.is_ante_enabled(),
                    ante == AnteRulesetMode::EnabledUnanimousOnly
                );
                assert_eq!(
                    eff.allows_forged_variants(),
                    forged == ForgedVariantPolicy::ForgedEnabled
                );
                assert!(seen_hashes.insert(eff.effective_ruleset_hash));
            }
        }
    }
    assert_eq!(seen_hashes.len(), 8);

    // Four-seat parity rejects visibility or format drift.
    let ov = canonicalize_rule0_overrides(&["Sol Ring"], &[]).expect("overrides");
    let hash = compute_canonical_ruleset_parity_hash(
        FormatId::Commander,
        DecklistVisibility::Closed,
        false,
        &ov,
    );
    let mut pod = [0u8, 1, 2, 3].map(|seat_index| SeatRulesetParityView {
        seat_index,
        format: FormatId::Commander,
        visibility: DecklistVisibility::Closed,
        ruleset_hash: hash,
    });
    assert_eq!(verify_four_seat_ruleset_parity(&pod), Ok(hash));

    pod[2].visibility = DecklistVisibility::Open;
    assert_eq!(
        verify_four_seat_ruleset_parity(&pod),
        Err(Rule0ParityError::VisibilityMismatch {
            seat_index: 2,
            expected: DecklistVisibility::Closed,
            actual: DecklistVisibility::Open,
        })
    );

    pod[2].visibility = DecklistVisibility::Closed;
    pod[1].format = FormatId::Standard;
    assert_eq!(
        verify_four_seat_ruleset_parity(&pod),
        Err(Rule0ParityError::FormatMismatch {
            seat_index: 1,
            expected: FormatId::Commander,
            actual: FormatId::Standard,
        })
    );
}

#[test]
fn starter_deck_protection_and_ante_disabled_defaults() {
    for fmt in FormatId::ALL {
        let eff = EffectiveRuleset::from_base(builtin_ruleset(fmt));
        assert_eq!(eff.ante_mode, AnteRulesetMode::Disabled);
        assert!(!eff.is_ante_enabled());
        assert_eq!(eff.decklist_visibility, DecklistVisibility::Closed);
        assert_eq!(
            eff.forged_variant_policy,
            ForgedVariantPolicy::TournamentNormalized
        );
    }

    assert_eq!(
        evaluate_starter_floor_pure(true, false, false),
        StarterFloorDecision::LegalStarterFloor
    );
    assert!(evaluate_starter_floor_pure(true, false, false).is_legal());
    assert_eq!(
        evaluate_starter_floor_pure(true, false, true),
        StarterFloorDecision::LegalBaseFormat
    );
    assert_eq!(
        evaluate_starter_floor_pure(true, true, true),
        StarterFloorDecision::RejectedAdminOverride
    );
    assert!(!evaluate_starter_floor_pure(true, true, true).is_legal());
    assert_eq!(
        evaluate_starter_floor_pure(false, false, false),
        StarterFloorDecision::RejectedBaseFormat
    );
    assert_eq!(
        evaluate_starter_floor_pure(false, true, true),
        StarterFloorDecision::LegalBaseFormat
    );
}

#[test]
fn commander_color_identity_hybrid_relaxation_and_tiny_leaders_mv_cap() {
    let catalog = default_extended_catalog();
    let base = builtin_ruleset(FormatId::Commander);
    let mono_u = ColorIdentity::from_color(Color::Blue);
    let strict_eff = EffectiveRuleset::from_base(base.clone());

    let bolt = is_card_legal_in_ruleset("Lightning Bolt", mono_u, &strict_eff, &catalog);
    assert!(!bolt.is_legal);
    assert_eq!(bolt.status, CardLegalityStatus::ColorIdentityViolation);

    let ashiok_strict =
        is_card_legal_in_ruleset("Ashiok, Dream Render", mono_u, &strict_eff, &catalog);
    assert!(!ashiok_strict.is_legal);
    assert_eq!(
        ashiok_strict.status,
        CardLegalityStatus::ColorIdentityViolation
    );

    // Hybrid relaxation allows U/B hybrid Ashiok inside mono-U, still blocks R Bolt.
    let hybrid_eff = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            hybrid_counts_as_either_color: Some(true),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("hybrid override");
    let ashiok_ok = is_card_legal_in_ruleset("Ashiok, Dream Render", mono_u, &hybrid_eff, &catalog);
    assert!(ashiok_ok.is_legal);
    assert_eq!(ashiok_ok.rule0_badge, CardRule0Badge::HybridRelaxed);
    assert!(!is_card_legal_in_ruleset("Lightning Bolt", mono_u, &hybrid_eff, &catalog).is_legal);

    // Turning off color identity allows Bolt with ColorIdentityRelaxed badge.
    let relaxed_eff = apply_ruleset_override(
        &base,
        &LobbyRulesetOverride {
            enforce_color_identity: Some(false),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("relaxed CI");
    let bolt_ok = is_card_legal_in_ruleset("Lightning Bolt", mono_u, &relaxed_eff, &catalog);
    assert!(bolt_ok.is_legal);
    assert_eq!(bolt_ok.rule0_badge, CardRule0Badge::ColorIdentityRelaxed);

    // Tiny Leaders rejects MV > 3 (Urza MV 4) unless Rule-0 relaxes max MV.
    let tl_base = builtin_ruleset(FormatId::TinyLeaders);
    let tl_eff = EffectiveRuleset::from_base(tl_base.clone());
    let mut tl_deck = DeckList::new();
    tl_deck
        .commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    tl_deck.deck.push(DeckEntry::new(49, "Island"));
    let tl_report = validate_deck_against_ruleset(&tl_deck, &tl_eff, &catalog);
    assert!(!tl_report.is_legal);
    assert!(
        tl_report
            .deck_issues
            .iter()
            .any(|i| matches!(i, DeckIssue::ManaValueCapExceeded { max_mv: 3, .. }))
    );

    let tl_unlimited = apply_ruleset_override(
        &tl_base,
        &LobbyRulesetOverride {
            unlimited_mana_value: true,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("unlimited MV");
    let tl_ok = validate_deck_against_ruleset(&tl_deck, &tl_unlimited, &catalog);
    assert!(
        tl_ok
            .deck_issues
            .iter()
            .all(|i| !matches!(i, DeckIssue::ManaValueCapExceeded { .. }))
    );
}

#[test]
fn duplicate_limits_singleton_and_custom_copy_overrides() {
    let catalog = default_extended_catalog();
    let std_base = builtin_ruleset(FormatId::Standard);

    // Lower Standard copy limit from 4 -> 2.
    let cap2 = apply_ruleset_override(
        &std_base,
        &LobbyRulesetOverride {
            copy_limit_override: Some(2),
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("copy limit 2");
    let mut deck = DeckList::new();
    deck.deck.push(DeckEntry::new(3, "Lightning Bolt"));
    deck.deck.push(DeckEntry::new(57, "Mountain"));
    let r2 = validate_deck_against_ruleset(&deck, &cap2, &catalog);
    assert!(!r2.is_legal);
    assert!(r2.card_issues.iter().any(|i| matches!(
        i,
        CardIssue::CopyLimitExceeded {
            max_copies: 2,
            actual_copies: 3,
            ..
        }
    )));

    // Remove copy limit completely.
    let unlim = apply_ruleset_override(
        &std_base,
        &LobbyRulesetOverride {
            unlimited_copies: true,
            ..LobbyRulesetOverride::default()
        },
        0,
        0,
    )
    .expect("unlimited copies");
    let mut spam_deck = DeckList::new();
    spam_deck.deck.push(DeckEntry::new(10, "Lightning Bolt"));
    spam_deck.deck.push(DeckEntry::new(50, "Mountain"));
    assert!(validate_deck_against_ruleset(&spam_deck, &unlim, &catalog).is_legal);

    // Pure Commander 100-card singleton + Partner CI union validator.
    let partner_a = CommanderDeckCardEntry {
        card_id: 1,
        quantity: 1,
        color_identity_mask: 0b00001, // W
        is_basic_land: false,
        is_commander: true,
    };
    let partner_b = CommanderDeckCardEntry {
        card_id: 2,
        quantity: 1,
        color_identity_mask: 0b00010, // U
        is_basic_land: false,
        is_commander: true,
    };
    let lands = CommanderDeckCardEntry {
        card_id: 3,
        quantity: 98,
        color_identity_mask: 0b00011,
        is_basic_land: true,
        is_commander: false,
    };
    assert_eq!(
        validate_commander_100_singleton_and_ci(&[partner_a, partner_b, lands]),
        Ok(0b00011)
    );

    // Reject wrong size, missing commander, duplicate non-basic, and off-color card.
    assert_eq!(
        validate_commander_100_singleton_and_ci(&[partner_a, lands]),
        Err(CommanderValidationError::InvalidDeckSize {
            total: 99,
            expected: COMMANDER_EXACT_DECK_SIZE,
        })
    );
    assert_eq!(
        validate_commander_100_singleton_and_ci(&[CommanderDeckCardEntry {
            quantity: 100,
            ..lands
        }]),
        Err(CommanderValidationError::InvalidCommanderCount { count: 0 })
    );
    assert_eq!(
        validate_commander_100_singleton_and_ci(&[
            partner_a,
            CommanderDeckCardEntry {
                card_id: 10,
                quantity: 2,
                color_identity_mask: 0,
                is_basic_land: false,
                is_commander: false,
            },
            CommanderDeckCardEntry {
                quantity: 97,
                ..lands
            },
        ]),
        Err(CommanderValidationError::SingletonViolation {
            card_id: 10,
            copies: 2,
        })
    );
    assert_eq!(
        validate_commander_100_singleton_and_ci(&[
            partner_a,
            CommanderDeckCardEntry {
                card_id: 11,
                quantity: 1,
                color_identity_mask: 0b01000, // R outside W
                is_basic_land: false,
                is_commander: false,
            },
            CommanderDeckCardEntry {
                quantity: 98,
                color_identity_mask: 0b00001,
                ..lands
            },
        ]),
        Err(CommanderValidationError::ColorIdentityViolation {
            card_id: 11,
            offending_mask: 0b01000,
        })
    );
}

#[test]
fn malformed_and_boundary_rule0_override_inputs_fail_closed() {
    let base = builtin_ruleset(FormatId::Commander);

    assert!(matches!(
        apply_ruleset_override(
            &base,
            &LobbyRulesetOverride {
                starting_life_override: Some(0),
                ..LobbyRulesetOverride::default()
            },
            0,
            0
        ),
        Err(RulesetError::NonPositiveStartingLife { life: 0 })
    ));
    assert!(matches!(
        apply_ruleset_override(
            &base,
            &LobbyRulesetOverride {
                starting_life_override: Some(10_001),
                ..LobbyRulesetOverride::default()
            },
            0,
            0
        ),
        Err(RulesetError::LimitExceeded { .. })
    ));
    assert!(matches!(
        apply_ruleset_override(
            &base,
            &LobbyRulesetOverride {
                copy_limit_override: Some(0),
                ..LobbyRulesetOverride::default()
            },
            0,
            0
        ),
        Err(RulesetError::InvalidCopyLimit { limit: 0 })
    ));
    assert!(matches!(
        apply_ruleset_override(
            &base,
            &LobbyRulesetOverride {
                min_deck_size_override: Some(0),
                ..LobbyRulesetOverride::default()
            },
            0,
            0
        ),
        Err(RulesetError::InvalidMinDeckSize { min: 0 })
    ));
    assert!(matches!(
        apply_ruleset_override(
            &base,
            &LobbyRulesetOverride {
                min_deck_size_override: Some(120),
                max_deck_size_override: Some(60),
                ..LobbyRulesetOverride::default()
            },
            0,
            0
        ),
        Err(RulesetError::InvalidDeckSizeRange { min: 120, max: 60 })
    ));

    // Reject oversized card override list (513 > 512).
    let too_many: BTreeSet<String> = (0..513).map(|i| format!("card-{i}")).collect();
    assert!(matches!(
        apply_ruleset_override(
            &base,
            &LobbyRulesetOverride {
                unbanned_cards: too_many,
                ..LobbyRulesetOverride::default()
            },
            0,
            0
        ),
        Err(RulesetError::LimitExceeded { .. })
    ));

    // Reject oversized custom label (129 > 128) and BiDi / control characters.
    for bad_label in [
        "x".repeat(129),
        "ok\u{202E}rtl".to_owned(),
        "ok\nline".to_owned(),
        "ok\0nul".to_owned(),
    ] {
        assert!(matches!(
            apply_ruleset_override(
                &base,
                &LobbyRulesetOverride {
                    custom_label: Some(bad_label),
                    ..LobbyRulesetOverride::default()
                },
                0,
                0
            ),
            Err(RulesetError::LimitExceeded { .. })
        ));
    }

    // Reject empty names and case-insensitive conflicts in canonicalize_rule0_overrides.
    assert_eq!(
        canonicalize_rule0_overrides(&["   "], &[]),
        Err(Rule0ParityError::EmptyOverrideCardName)
    );
    assert_eq!(
        canonicalize_rule0_overrides(&["Sol Ring"], &["  sol ring  "]),
        Err(Rule0ParityError::ConflictingOverrides {
            cards: vec!["sol ring".to_owned()],
        })
    );
}
