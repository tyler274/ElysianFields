#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    BanlistOverrideDecision, BanlistOverrideFlags, COMMANDER_EXACT_DECK_SIZE,
    CommanderDeckCardEntry, FormatId, LobbyRulesetOverride, RulesetError, apply_ruleset_override,
    builtin_ruleset, is_card_playable_under_override, is_color_identity_subset_pure,
    normalize_card_name, offending_color_bits_pure, resolve_rule0_banlist_override_pure,
    validate_commander_100_singleton_and_ci,
};

#[test]
fn normalize_card_name_and_override_text_block_extended_invisible_and_c1_controls() {
    let obfuscated = concat!(
        "  Bl\u{00AD}ack\u{061C}\t\u{180E}Lo\u{2060}t\u{2061}u\u{2062}s",
        "\u{2063}\u{2064}\u{2065}\u{200B}\u{202E}\u{FEFF}\u{0000}\u{0085}  "
    );
    assert_eq!(normalize_card_name(obfuscated), "black lotus");

    let base = builtin_ruleset(FormatId::Commander);
    for bad in [
        "Black\u{00AD}Lotus",
        "Black\u{061C}Lotus",
        "Black\u{180E}Lotus",
        "Black\u{2060}Lotus",
        "Black\u{2063}Lotus",
        "Black\u{0085}Lotus",
    ] {
        let cfg = LobbyRulesetOverride {
            house_banned_cards: BTreeSet::from([bad.to_owned()]),
            ..LobbyRulesetOverride::default()
        };
        assert!(matches!(
            apply_ruleset_override(&base, &cfg, 0, 0),
            Err(RulesetError::LimitExceeded { .. })
        ));
    }
}

#[test]
fn rule0_override_precedence_and_admin_authorization_fail_closed() {
    let base = builtin_ruleset(FormatId::Commander);
    let cfg = LobbyRulesetOverride {
        disable_banlist: true,
        ..LobbyRulesetOverride::default()
    };
    assert_eq!(
        apply_ruleset_override(&base, &cfg, 0, 1),
        Err(RulesetError::UnauthorizedAdmin {
            admin_seat: 0,
            actor_seat: 1,
        })
    );

    let conflict = resolve_rule0_banlist_override_pure(BanlistOverrideFlags {
        standard_banned: false,
        admin_allowlisted: true,
        admin_denylisted: true,
    });
    assert_eq!(conflict, BanlistOverrideDecision::ConflictFailClosed);
    assert!(!is_card_playable_under_override(conflict));
}

#[test]
fn commander_100_singleton_and_color_identity_bounds_hold() {
    assert!(is_color_identity_subset_pure(0b0001_0001, 0b0001_1111));
    assert!(!is_color_identity_subset_pure(0b0010_0010, 0b0000_0001));
    assert_eq!(
        offending_color_bits_pure(0b1110_0010, 0b0000_0001),
        0b0000_0010
    );

    let mut entries = vec![
        CommanderDeckCardEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: 0b0000_0011,
            is_basic_land: false,
            is_commander: true,
        },
        CommanderDeckCardEntry {
            card_id: 2,
            quantity: (COMMANDER_EXACT_DECK_SIZE - 1) as u8,
            color_identity_mask: 0b0000_0001,
            is_basic_land: true,
            is_commander: false,
        },
    ];
    assert_eq!(
        validate_commander_100_singleton_and_ci(&entries),
        Ok(0b0000_0011)
    );

    // Off-color card rejected.
    entries[1].color_identity_mask = 0b0000_0100;
    assert!(validate_commander_100_singleton_and_ci(&entries).is_err());
}
