//! G144.20 QA suite for `ef-mtg-deckbuilder`.
//!
//! Covers server-authoritative admin override bounds, RLO/control/non-ASCII
//! house-rule tag rejection, banlist precedence (house-ban > unban > standard),
//! and closed-decklist redaction for opponents and spectators.

#![forbid(unsafe_code)]

use ef_mtg_deckbuilder::{
    AdminOverrideConfig, AdminOverrideConfigError, AdminValidatedCard, BanlistPolicy,
    CardBanMembership, DecklistViewerRole, DecklistVisibility, LegalityVerdict,
    MAX_HOUSE_RULE_TAG_BYTES, is_card_effectively_banned_pure, validate_admin_override_config,
    validate_commander_with_admin_overrides,
};

#[test]
fn admin_override_tags_reject_bidi_control_non_ascii_and_oversize() {
    for bad_tag in [
        "",
        "   ",
        "bad\u{202E}tag",
        "bad\x1btag",
        "bad\ntag",
        "bad\x00tag",
        &"x".repeat(MAX_HOUSE_RULE_TAG_BYTES + 1),
    ] {
        let cfg = AdminOverrideConfig {
            house_rule_tags: vec![bad_tag.to_owned()],
            ..AdminOverrideConfig::default()
        };
        assert!(
            matches!(
                validate_admin_override_config(&cfg),
                Err(AdminOverrideConfigError::InvalidHouseRuleTag { .. })
            ),
            "expected tag rejection for {bad_tag:?}"
        );
    }

    assert!(is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: false,
        disable_standard_banlist: true,
        in_unban_allowlist: true,
        in_extra_banlist: true,
    }));
}

#[test]
fn closed_decklist_validation_redacts_opponents_and_spectators() {
    let cards = vec![
        AdminValidatedCard {
            card_id: "cmd-1".to_owned(),
            card_name: "White Commander".to_owned(),
            quantity: 1,
            color_identity_mask: 0b00001,
            is_commander: true,
            is_basic_land: false,
            is_repeatable_allowed: false,
        },
        AdminValidatedCard {
            card_id: "land-1".to_owned(),
            card_name: "Plains".to_owned(),
            quantity: 99,
            color_identity_mask: 0b00001,
            is_commander: false,
            is_basic_land: true,
            is_repeatable_allowed: false,
        },
    ];
    let cfg = AdminOverrideConfig {
        visibility: DecklistVisibility::Closed,
        banlist_policy: BanlistPolicy::default(),
        ..AdminOverrideConfig::default()
    };

    for viewer in [DecklistViewerRole::Opponent, DecklistViewerRole::Spectator] {
        let rep = validate_commander_with_admin_overrides(&cards, &cfg, viewer).expect("validate");
        assert_eq!(rep.verdict, LegalityVerdict::StandardLegal);
        assert!(rep.redacted_for_viewer);
        assert_eq!(rep.visible_total_cards, None);
        assert!(rep.visible_card_ids.is_empty());
        assert!(rep.visible_issues.is_empty());
    }

    let host_rep =
        validate_commander_with_admin_overrides(&cards, &cfg, DecklistViewerRole::HostValidator)
            .expect("host validate");
    assert!(!host_rep.redacted_for_viewer);
    assert_eq!(host_rep.visible_total_cards, Some(100));
    assert_eq!(host_rep.visible_card_ids.len(), 2);
}
