//! G146.79 E2E tests for `ef-format-ruleset-engine`.
//!
//! Covers control/invisible/bidi sanitization in card-name normalization and
//! Rule-0 overrides, fail-closed admin auth, conflict precedence, and
//! Commander 100-card singleton + color-identity bounds.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    BanlistOverrideDecision, BanlistOverrideFlags, COMMANDER_EXACT_DECK_SIZE,
    CommanderDeckCardEntry, FormatId, LobbyRulesetOverride, RulesetError, apply_ruleset_override,
    builtin_ruleset, is_card_playable_under_override, normalize_card_name,
    resolve_rule0_banlist_override_pure, validate_commander_100_singleton_and_ci,
};

#[test]
fn ruleset_sanitization_auth_conflict_and_ci_bounds_hold() {
    assert_eq!(
        normalize_card_name("  Sol\u{200B}\u{202E}\u{00AD}\x00\u{0085} Ring\u{FEFF}  "),
        "sol ring"
    );

    let base = builtin_ruleset(FormatId::Commander);
    let unauth = LobbyRulesetOverride {
        disable_banlist: true,
        ..LobbyRulesetOverride::default()
    };
    assert_eq!(
        apply_ruleset_override(&base, &unauth, 0, 2),
        Err(RulesetError::UnauthorizedAdmin {
            admin_seat: 0,
            actor_seat: 2,
        })
    );

    let bad_override = LobbyRulesetOverride {
        house_banned_cards: BTreeSet::from(["Card\u{202E}Name".to_owned()]),
        ..LobbyRulesetOverride::default()
    };
    assert!(matches!(
        apply_ruleset_override(&base, &bad_override, 0, 0),
        Err(RulesetError::LimitExceeded { .. })
    ));

    let conflict = resolve_rule0_banlist_override_pure(BanlistOverrideFlags {
        standard_banned: false,
        admin_allowlisted: true,
        admin_denylisted: true,
    });
    assert_eq!(conflict, BanlistOverrideDecision::ConflictFailClosed);
    assert!(!is_card_playable_under_override(conflict));

    let entries = vec![
        CommanderDeckCardEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: 0b00010,
            is_basic_land: false,
            is_commander: true,
        },
        CommanderDeckCardEntry {
            card_id: 2,
            quantity: (COMMANDER_EXACT_DECK_SIZE - 1) as u8,
            color_identity_mask: 0b00010,
            is_basic_land: true,
            is_commander: false,
        },
    ];
    assert_eq!(
        validate_commander_100_singleton_and_ci(&entries),
        Ok(0b00010)
    );
}
