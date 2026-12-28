//! G143.17 QA suite for `ef-mtg-deckbuilder`:
//! - Canonical Rule-0 validation privacy across all 4 `DecklistViewerRole`s (`Closed` vs `Open`)
//! - Partner / Friends-Forever / Background color-identity union and Ante starter exemption
//! - Server-authoritative admin override config bounds and honest `LegalityVerdict` reporting
//! - Malformed decklist parsing errors and ASCII-safe display text guarantees

#![forbid(unsafe_code)]

use ef_mtg_deckbuilder::{
    AdminOverrideConfig, AdminOverrideConfigError, AdminValidatedCard, AnteRulesetMode,
    BanlistPolicy, CanonicalPairKind, CanonicalRule0Input, DeckFormat, DeckParseError,
    DecklistViewerRole, DecklistVisibility, LegalityVerdict, MAX_ADMIN_COPY_LIMIT,
    MAX_HOUSE_RULE_TAG_BYTES, MAX_HOUSE_RULE_TAGS, MAX_OVERRIDE_DECK_SIZE, MIN_OVERRIDE_DECK_SIZE,
    OverrideValidationIssue, Rule0CardSpec, WUBRG_CI_B, WUBRG_CI_R, WUBRG_CI_U, WUBRG_CI_W,
    ascii_safe_display_text, can_read_decklist, evaluate_ante_starter_exemption, is_card_ci_legal,
    parse_decklist, partner_ci_union, validate_admin_override_config, validate_canonical_rule0,
    validate_commander_with_admin_overrides,
};

#[test]
fn canonical_rule0_redacts_closed_decklists_and_prevents_canary_leaks() {
    let secret_legal = "CANARY_SECRET_LEGAL_CARD";
    let secret_illegal = "CANARY_SECRET_OFFCOLOR_CARD";
    let canaries = [secret_legal, secret_illegal];

    for raw_role in 0_u8..4 {
        let viewer = DecklistViewerRole::from_u8_mod(raw_role);
        let input = CanonicalRule0Input {
            visibility: DecklistVisibility::Closed,
            viewer,
            pair_kind: CanonicalPairKind::Partner,
            primary_commander_ci: WUBRG_CI_W,
            secondary_commander_ci: Some(WUBRG_CI_U),
            ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
            is_starter_deck: true,
            deck_cards: vec![
                Rule0CardSpec {
                    name: secret_legal.to_owned(),
                    color_identity_mask: WUBRG_CI_W | WUBRG_CI_U,
                },
                Rule0CardSpec {
                    name: secret_illegal.to_owned(),
                    color_identity_mask: WUBRG_CI_R,
                },
            ],
        };

        let result_a = validate_canonical_rule0(&input);
        let result_b = validate_canonical_rule0(&input);
        assert_eq!(result_a, result_b);
        assert_eq!(result_a.digest_fnv1a64, result_b.digest_fnv1a64);
        assert_eq!(result_a.union_ci_mask, WUBRG_CI_W | WUBRG_CI_U);
        assert_eq!(result_a.ci_violation_count, 1);
        assert!(!result_a.is_legal);
        assert!(result_a.exemption.wager_exempt);
        assert!(!result_a.exemption.can_be_lost_in_ante);
        assert_eq!(result_a.exemption.learned_designs_at_risk, 0);

        if can_read_decklist(DecklistVisibility::Closed, viewer) {
            assert!(!result_a.cards_redacted);
            assert!(result_a.leaks_any_canary(&canaries));
        } else {
            assert!(result_a.cards_redacted);
            assert!(result_a.visible_card_names.is_empty());
            assert!(result_a.visible_violation_names.is_empty());
            assert!(!result_a.leaks_any_canary(&canaries));
        }
    }

    assert_eq!(
        partner_ci_union(WUBRG_CI_W, Some(WUBRG_CI_B)),
        WUBRG_CI_W | WUBRG_CI_B
    );
    assert!(is_card_ci_legal(WUBRG_CI_W, WUBRG_CI_W | WUBRG_CI_B));
    assert!(!is_card_ci_legal(WUBRG_CI_U, WUBRG_CI_W | WUBRG_CI_B));

    let non_starter = evaluate_ante_starter_exemption(AnteRulesetMode::EnabledUnanimousOnly, false);
    assert!(non_starter.can_be_lost_in_ante);
    assert_eq!(non_starter.learned_designs_at_risk, 0);
}

#[test]
fn admin_override_config_bounds_and_honest_verdict_redaction() {
    assert_eq!(
        validate_admin_override_config(&AdminOverrideConfig::default()),
        Ok(())
    );

    let mut bad_size = AdminOverrideConfig {
        exact_deck_size: MIN_OVERRIDE_DECK_SIZE - 1,
        ..AdminOverrideConfig::default()
    };
    assert!(matches!(
        validate_admin_override_config(&bad_size),
        Err(AdminOverrideConfigError::DeckSizeOutOfBounds { .. })
    ));
    bad_size.exact_deck_size = MAX_OVERRIDE_DECK_SIZE + 1;
    assert!(matches!(
        validate_admin_override_config(&bad_size),
        Err(AdminOverrideConfigError::DeckSizeOutOfBounds { .. })
    ));

    let mut bad_copy = AdminOverrideConfig {
        copy_limit: 0,
        ..AdminOverrideConfig::default()
    };
    assert!(matches!(
        validate_admin_override_config(&bad_copy),
        Err(AdminOverrideConfigError::CopyLimitOutOfBounds { .. })
    ));
    bad_copy.copy_limit = MAX_ADMIN_COPY_LIMIT + 1;
    assert!(matches!(
        validate_admin_override_config(&bad_copy),
        Err(AdminOverrideConfigError::CopyLimitOutOfBounds { .. })
    ));

    let too_many_tags = AdminOverrideConfig {
        house_rule_tags: (0..=MAX_HOUSE_RULE_TAGS)
            .map(|i| format!("tag-{i}"))
            .collect(),
        ..AdminOverrideConfig::default()
    };
    assert!(matches!(
        validate_admin_override_config(&too_many_tags),
        Err(AdminOverrideConfigError::TooManyHouseRuleTags { .. })
    ));

    let non_ascii_tag = AdminOverrideConfig {
        house_rule_tags: vec!["house\u{2014}rule".to_owned()],
        ..AdminOverrideConfig::default()
    };
    assert!(matches!(
        validate_admin_override_config(&non_ascii_tag),
        Err(AdminOverrideConfigError::InvalidHouseRuleTag { index: 0, .. })
    ));

    let long_tag = AdminOverrideConfig {
        house_rule_tags: vec!["x".repeat(MAX_HOUSE_RULE_TAG_BYTES + 1)],
        ..AdminOverrideConfig::default()
    };
    assert!(matches!(
        validate_admin_override_config(&long_tag),
        Err(AdminOverrideConfigError::InvalidHouseRuleTag { index: 0, .. })
    ));

    // 40-card deck legal only under admin override (exact_deck_size = 40, copy_limit = 2).
    let cards = vec![
        AdminValidatedCard {
            card_id: "cmd-01".to_owned(),
            card_name: "Commander One".to_owned(),
            quantity: 1,
            color_identity_mask: WUBRG_CI_W | WUBRG_CI_U,
            is_commander: true,
            is_basic_land: false,
            is_repeatable_allowed: false,
        },
        AdminValidatedCard {
            card_id: "secret-01".to_owned(),
            card_name: "Secret Card".to_owned(),
            quantity: 2,
            color_identity_mask: WUBRG_CI_U,
            is_commander: false,
            is_basic_land: false,
            is_repeatable_allowed: false,
        },
        AdminValidatedCard {
            card_id: "plains".to_owned(),
            card_name: "Plains".to_owned(),
            quantity: 37,
            color_identity_mask: WUBRG_CI_W,
            is_commander: false,
            is_basic_land: true,
            is_repeatable_allowed: false,
        },
    ];

    let mut override_cfg = AdminOverrideConfig {
        exact_deck_size: 40,
        copy_limit: 2,
        visibility: DecklistVisibility::Closed,
        ..AdminOverrideConfig::default()
    };
    let host_rep = validate_commander_with_admin_overrides(
        &cards,
        &override_cfg,
        DecklistViewerRole::HostValidator,
    )
    .expect("valid override config");
    assert_eq!(host_rep.verdict, LegalityVerdict::AdminOverrideLegal);
    assert!(host_rep.audit.overrides_active);
    assert!(!host_rep.redacted_for_viewer);
    assert_eq!(host_rep.visible_total_cards, Some(40));
    assert!(host_rep.visible_card_ids.iter().any(|id| id == "secret-01"));

    let opp_rep = validate_commander_with_admin_overrides(
        &cards,
        &override_cfg,
        DecklistViewerRole::Opponent,
    )
    .expect("valid opponent redacted report");
    assert_eq!(opp_rep.verdict, LegalityVerdict::AdminOverrideLegal);
    assert!(opp_rep.redacted_for_viewer);
    assert_eq!(opp_rep.visible_total_cards, None);
    assert!(opp_rep.visible_card_ids.is_empty());
    assert!(opp_rep.visible_issues.is_empty());
    assert_eq!(
        opp_rep.audit.override_digest,
        host_rep.audit.override_digest
    );

    // Extra house ban flips verdict to Illegal and hides card IDs from opponent.
    override_cfg.banlist_policy = BanlistPolicy {
        disable_banlist: false,
        standard_banned_cards: std::collections::BTreeSet::new(),
        unbanned_cards: std::collections::BTreeSet::new(),
        house_banned_cards: std::collections::BTreeSet::from(["Secret Card".to_owned()]),
    };
    let banned_host = validate_commander_with_admin_overrides(
        &cards,
        &override_cfg,
        DecklistViewerRole::HostValidator,
    )
    .expect("banned host report");
    assert_eq!(banned_host.verdict, LegalityVerdict::Illegal);
    assert!(banned_host.visible_issues.iter().any(|i| matches!(
        i,
        OverrideValidationIssue::BannedCard { card_id, house_banned: true } if card_id == "secret-01"
    )));
    let banned_opp = validate_commander_with_admin_overrides(
        &cards,
        &override_cfg,
        DecklistViewerRole::Spectator,
    )
    .expect("banned spectator report");
    assert!(banned_opp.redacted_for_viewer);
    assert_eq!(banned_opp.issue_count, banned_host.issue_count);
    assert!(banned_opp.visible_issues.is_empty());
}

#[test]
fn parse_errors_and_ascii_safe_display_helpers_never_panic() {
    assert!(matches!(
        parse_decklist("0 Plains"),
        Err(DeckParseError::ZeroQuantity { .. })
    ));
    assert!(matches!(
        parse_decklist("abc Sol Ring"),
        Err(DeckParseError::InvalidLine { .. })
    ));
    assert_eq!(DeckFormat::Commander100, DeckFormat::Commander100);

    let scrubbed = ascii_safe_display_text("Dan Heng \u{00B7} Imbibitor Lunae \u{2014} Test");
    assert!(scrubbed.is_ascii());
    assert!(!scrubbed.contains('\u{00B7}'));
    assert!(!scrubbed.contains('\u{2014}'));
}
