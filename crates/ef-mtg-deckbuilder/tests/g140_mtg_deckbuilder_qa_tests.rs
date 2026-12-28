#![forbid(unsafe_code)]

//! Integration QA covering deck size/singleton/copy-limit rules, 5-bit WUBRG
//! color identity union checks, banlist precedence, Rule-0 admin override
//! bounds and closed-decklist redaction, and deterministic digests.

use ef_mtg_deckbuilder::{
    AdminOverrideConfig, AdminOverrideConfigError, AdminValidatedCard, AnteRulesetMode,
    COMMANDER_EXACT_TOTAL, CanonicalPairKind, CanonicalRule0Input, CardBanMembership,
    CardCatalogSnapshot, DeckFormat, DeckLegalityIssue, DecklistViewerRole, DecklistVisibility,
    LegalityVerdict, MAX_ADMIN_COPY_LIMIT, MAX_OVERRIDE_DECK_SIZE, MIN_OVERRIDE_DECK_SIZE,
    OverrideValidationIssue, Rule0CardSpec, WUBRG_CI_B, WUBRG_CI_R, WUBRG_CI_U, WUBRG_CI_W,
    can_read_decklist, check_override_bounds_pure, is_card_ci_legal,
    is_card_effectively_banned_pure, parse_decklist, partner_ci_union,
    validate_admin_override_config, validate_canonical_rule0,
    validate_commander_with_admin_overrides, validate_deck_legality,
};

#[test]
fn deck_size_singleton_and_color_identity_legality_hold() {
    let catalog = CardCatalogSnapshot::from_hsr_catalog();

    // Standard 60-card legality rejects under-minimum mainboards and >15 sideboards.
    let too_small = parse_decklist("Deck\n40 Plains\n\nSideboard\n16 Mountain\n").expect("parse");
    let report = validate_deck_legality(&too_small, DeckFormat::Standard60, &catalog);
    assert!(!report.is_legal);
    assert!(
        report
            .issues
            .iter()
            .any(|i| matches!(i, DeckLegalityIssue::MainboardTooSmall { .. }))
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| matches!(i, DeckLegalityIssue::SideboardTooLarge { .. }))
    );

    // 5-bit WUBRG color-identity partner union checks.
    assert_eq!(COMMANDER_EXACT_TOTAL, 100);
    let wu = partner_ci_union(WUBRG_CI_W, Some(WUBRG_CI_U));
    assert!(is_card_ci_legal(WUBRG_CI_W, wu));
    assert!(is_card_ci_legal(WUBRG_CI_W | WUBRG_CI_U, wu));
    assert!(is_card_ci_legal(0, wu));
    assert!(!is_card_ci_legal(WUBRG_CI_R, wu));
    assert!(!is_card_ci_legal(WUBRG_CI_W | WUBRG_CI_B, wu));
}

#[test]
fn banlist_precedence_and_admin_override_bounds_fail_closed() {
    // Precedence: extra/house ban > disable_standard/unban > standard ban.
    assert!(is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: false,
        disable_standard_banlist: true,
        in_unban_allowlist: true,
        in_extra_banlist: true,
    }));
    assert!(!is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: true,
        disable_standard_banlist: false,
        in_unban_allowlist: true,
        in_extra_banlist: false,
    }));
    assert!(!is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: true,
        disable_standard_banlist: true,
        in_unban_allowlist: false,
        in_extra_banlist: false,
    }));
    assert!(is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: true,
        disable_standard_banlist: false,
        in_unban_allowlist: false,
        in_extra_banlist: false,
    }));

    assert!(!check_override_bounds_pure(MIN_OVERRIDE_DECK_SIZE - 1, 1));
    assert!(!check_override_bounds_pure(MAX_OVERRIDE_DECK_SIZE + 1, 1));
    assert!(!check_override_bounds_pure(100, 0));
    assert!(!check_override_bounds_pure(100, MAX_ADMIN_COPY_LIMIT + 1));

    let mut bad_cfg = AdminOverrideConfig {
        exact_deck_size: 100,
        copy_limit: 1,
        house_rule_tags: vec!["non-ascii-\u{2014}-tag".to_owned()],
        ..AdminOverrideConfig::default()
    };
    assert!(matches!(
        validate_admin_override_config(&bad_cfg),
        Err(AdminOverrideConfigError::InvalidHouseRuleTag { .. })
    ));
    bad_cfg.house_rule_tags.clear();
    bad_cfg.exact_deck_size = 39;
    assert!(matches!(
        validate_admin_override_config(&bad_cfg),
        Err(AdminOverrideConfigError::DeckSizeOutOfBounds { actual: 39, .. })
    ));
}

#[test]
fn closed_decklist_redaction_and_deterministic_digests_hold() {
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

    let cards = vec![
        AdminValidatedCard {
            card_id: "cmd-1".to_owned(),
            card_name: "Astral Lead".to_owned(),
            quantity: 1,
            color_identity_mask: WUBRG_CI_W,
            is_commander: true,
            is_basic_land: false,
            is_repeatable_allowed: false,
        },
        AdminValidatedCard {
            card_id: "land-1".to_owned(),
            card_name: "Plains".to_owned(),
            quantity: 99,
            color_identity_mask: 0,
            is_commander: false,
            is_basic_land: true,
            is_repeatable_allowed: false,
        },
    ];
    let mut cfg = AdminOverrideConfig {
        visibility: DecklistVisibility::Closed,
        ..AdminOverrideConfig::default()
    };
    cfg.banlist_policy
        .house_banned_cards
        .insert("Astral Lead".to_owned());

    let host_rep =
        validate_commander_with_admin_overrides(&cards, &cfg, DecklistViewerRole::HostValidator)
            .expect("host validation");
    let opp_rep =
        validate_commander_with_admin_overrides(&cards, &cfg, DecklistViewerRole::Opponent)
            .expect("opponent validation");
    assert_eq!(host_rep.verdict, LegalityVerdict::Illegal);
    assert!(host_rep.visible_issues.iter().any(|i| matches!(
        i,
        OverrideValidationIssue::BannedCard {
            house_banned: true,
            ..
        }
    )));
    assert!(!host_rep.redacted_for_viewer);
    assert!(opp_rep.redacted_for_viewer);
    assert!(opp_rep.visible_card_ids.is_empty());
    assert!(opp_rep.visible_issues.is_empty());
    assert_eq!(
        host_rep.audit.override_digest,
        opp_rep.audit.override_digest
    );

    // Canonical Rule-0 validation redacts secret card names and is deterministic.
    let input = CanonicalRule0Input {
        visibility: DecklistVisibility::Closed,
        viewer: DecklistViewerRole::Opponent,
        pair_kind: CanonicalPairKind::Partner,
        primary_commander_ci: WUBRG_CI_W,
        secondary_commander_ci: Some(WUBRG_CI_U),
        ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
        is_starter_deck: true,
        deck_cards: vec![Rule0CardSpec {
            name: "Secret Canary".to_owned(),
            color_identity_mask: WUBRG_CI_R,
        }],
    };
    let r1 = validate_canonical_rule0(&input);
    let r2 = validate_canonical_rule0(&input);
    assert_eq!(r1.digest_fnv1a64, r2.digest_fnv1a64);
    assert!(r1.cards_redacted);
    assert!(!r1.leaks_any_canary(&["Secret Canary"]));
    assert!(r1.exemption.wager_exempt);
    assert!(!r1.exemption.can_be_lost_in_ante);
    assert_eq!(r1.exemption.learned_designs_at_risk, 0);
}
