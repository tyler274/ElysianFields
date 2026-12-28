//! Integration tests for server-authoritative Commander validation and admin overrides.

use std::collections::BTreeSet;

use ef_mtg_deckbuilder::{
    ADMIN_OVERRIDE_KANI_HARNESS_COUNT, AdminOverrideConfig, AdminOverrideConfigError,
    AdminValidatedCard, BanlistPolicy, DecklistViewerRole, DecklistVisibility, LegalityVerdict,
    OverrideValidationIssue, WUBRG_CI_R, WUBRG_CI_W, validate_commander_with_admin_overrides,
};

fn standard_mono_white_100() -> Vec<AdminValidatedCard> {
    vec![
        AdminValidatedCard {
            card_id: "cmd-1".to_owned(),
            card_name: "Sample Commander".to_owned(),
            quantity: 1,
            color_identity_mask: WUBRG_CI_W,
            is_commander: true,
            is_basic_land: false,
            is_repeatable_allowed: false,
        },
        AdminValidatedCard {
            card_id: "sol-ring".to_owned(),
            card_name: "Sol Ring".to_owned(),
            quantity: 1,
            color_identity_mask: 0,
            is_commander: false,
            is_basic_land: false,
            is_repeatable_allowed: false,
        },
        AdminValidatedCard {
            card_id: "plains".to_owned(),
            card_name: "Plains".to_owned(),
            quantity: 98,
            color_identity_mask: WUBRG_CI_W,
            is_commander: false,
            is_basic_land: true,
            is_repeatable_allowed: false,
        },
    ]
}

#[test]
fn standard_commander_legality_ci_violation_and_banlist_checks() {
    let deck = standard_mono_white_100();
    let cfg = AdminOverrideConfig::default();

    let ok = validate_commander_with_admin_overrides(&deck, &cfg, DecklistViewerRole::Owner)
        .expect("valid default config");
    assert_eq!(ok.verdict, LegalityVerdict::StandardLegal);
    assert!(!ok.audit.overrides_active);
    assert_eq!(ok.visible_total_cards, Some(100));
    assert!(!ok.redacted_for_viewer);

    let mut off_color = deck.clone();
    off_color[1].color_identity_mask = WUBRG_CI_R;
    let bad_ci = validate_commander_with_admin_overrides(
        &off_color,
        &cfg,
        DecklistViewerRole::HostValidator,
    )
    .expect("valid config");
    assert_eq!(bad_ci.verdict, LegalityVerdict::Illegal);
    assert!(bad_ci.visible_issues.iter().any(|i| matches!(
        i,
        OverrideValidationIssue::ColorIdentityViolation { card_id, .. } if card_id == "sol-ring"
    )));

    let mut banned_cfg = cfg;
    banned_cfg.banlist_policy = BanlistPolicy {
        standard_banned_cards: BTreeSet::from(["Sol Ring".to_owned()]),
        ..BanlistPolicy::default()
    };
    let banned = validate_commander_with_admin_overrides(
        &deck,
        &banned_cfg,
        DecklistViewerRole::HostValidator,
    )
    .expect("valid config");
    assert_eq!(banned.verdict, LegalityVerdict::Illegal);
    assert!(banned.visible_issues.iter().any(|i| matches!(
        i,
        OverrideValidationIssue::BannedCard { card_id, house_banned: false } if card_id == "sol-ring"
    )));
    assert_eq!(ADMIN_OVERRIDE_KANI_HARNESS_COUNT, 2);
}

#[test]
fn admin_override_audit_and_closed_decklist_redaction_hold() {
    let deck = standard_mono_white_100();
    let cfg = AdminOverrideConfig {
        exact_deck_size: 100,
        copy_limit: 1,
        enforce_color_identity: true,
        visibility: DecklistVisibility::Closed,
        banlist_policy: BanlistPolicy {
            standard_banned_cards: BTreeSet::from(["Sol Ring".to_owned()]),
            disable_banlist: false,
            unbanned_cards: BTreeSet::from(["sol ring".to_owned()]),
            house_banned_cards: BTreeSet::new(),
        },
        house_rule_tags: vec!["playtest-unban".to_owned()],
    };

    let host =
        validate_commander_with_admin_overrides(&deck, &cfg, DecklistViewerRole::HostValidator)
            .expect("valid override config");
    assert_eq!(host.verdict, LegalityVerdict::AdminOverrideLegal);
    assert!(host.audit.overrides_active);
    assert_eq!(host.audit.unbanned_cards, vec!["sol ring".to_owned()]);
    assert!(!host.redacted_for_viewer);
    assert_eq!(host.visible_card_ids.len(), 3);

    for hidden_viewer in [DecklistViewerRole::Opponent, DecklistViewerRole::Spectator] {
        let proj = validate_commander_with_admin_overrides(&deck, &cfg, hidden_viewer)
            .expect("valid override config");
        assert_eq!(proj.verdict, LegalityVerdict::AdminOverrideLegal);
        assert!(proj.redacted_for_viewer);
        assert_eq!(proj.visible_total_cards, None);
        assert!(proj.visible_card_ids.is_empty());
        assert!(proj.visible_issues.is_empty());
        assert_eq!(proj.audit.override_digest, host.audit.override_digest);
    }

    let mut bad_cfg = cfg;
    bad_cfg.exact_deck_size = 10;
    assert!(matches!(
        validate_commander_with_admin_overrides(&deck, &bad_cfg, DecklistViewerRole::Owner),
        Err(AdminOverrideConfigError::DeckSizeOutOfBounds { .. })
    ));
}
