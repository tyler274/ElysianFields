//! Integration tests for
//! `ef_format_ruleset_engine::custom_banlist_and_color_identity_bounds`.

use std::collections::BTreeSet;

use ef_format_ruleset_engine::{
    BanlistOverrideDecision, BanlistOverrideFlags, COMMANDER_EXACT_DECK_SIZE,
    CUSTOM_BANLIST_CI_KANI_HARNESS_COUNT, CommanderDeckCardEntry, CommanderValidationError,
    WUBRG_COLOR_MASK_MAX, evaluate_card_banlist_override, is_card_playable_under_override,
    is_color_identity_subset_pure, offending_color_bits_pure, resolve_rule0_banlist_override_pure,
    validate_commander_100_singleton_and_ci,
};

fn build_valid_dimir_deck() -> Vec<CommanderDeckCardEntry> {
    let mut entries = vec![
        // Dimir (U | B = 0b00110) commander.
        CommanderDeckCardEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: 0b00110,
            is_basic_land: false,
            is_commander: true,
        },
        // 36 basic Islands (U = 0b00010).
        CommanderDeckCardEntry {
            card_id: 2,
            quantity: 36,
            color_identity_mask: 0b00010,
            is_basic_land: true,
            is_commander: false,
        },
    ];
    // 63 unique non-basic U/B/colorless cards.
    for id in 10..73u32 {
        entries.push(CommanderDeckCardEntry {
            card_id: id,
            quantity: 1,
            color_identity_mask: if id % 2 == 0 { 0b00100 } else { 0b00000 },
            is_basic_land: false,
            is_commander: false,
        });
    }
    entries
}

#[test]
fn commander_100_singleton_and_wubrg_ci_validation() {
    assert_eq!(CUSTOM_BANLIST_CI_KANI_HARNESS_COUNT, 2);
    assert_eq!(COMMANDER_EXACT_DECK_SIZE, 100);
    assert_eq!(WUBRG_COLOR_MASK_MAX, 0x1F);

    let deck = build_valid_dimir_deck();
    let ci = validate_commander_100_singleton_and_ci(&deck).expect("valid 100-card Dimir deck");
    assert_eq!(ci, 0b00110);

    // Non-basic singleton violation.
    let mut dup_deck = deck.clone();
    dup_deck[2].quantity = 2;
    dup_deck.pop();
    assert!(matches!(
        validate_commander_100_singleton_and_ci(&dup_deck),
        Err(CommanderValidationError::SingletonViolation {
            card_id: 10,
            copies: 2
        })
    ));

    // Out-of-identity Red pip (R = 0b01000).
    let mut bad_ci_deck = deck.clone();
    bad_ci_deck[2].color_identity_mask = 0b01010;
    assert!(matches!(
        validate_commander_100_singleton_and_ci(&bad_ci_deck),
        Err(CommanderValidationError::ColorIdentityViolation {
            card_id: 10,
            offending_mask: 0b01000
        })
    ));

    // Invalid deck size (99).
    let mut short_deck = deck.clone();
    short_deck.pop();
    assert!(matches!(
        validate_commander_100_singleton_and_ci(&short_deck),
        Err(CommanderValidationError::InvalidDeckSize {
            total: 99,
            expected: 100
        })
    ));

    // Zero commanders rejected.
    let mut no_cmdr = deck;
    no_cmdr[0].is_commander = false;
    assert!(matches!(
        validate_commander_100_singleton_and_ci(&no_cmdr),
        Err(CommanderValidationError::InvalidCommanderCount { count: 0 })
    ));

    assert!(is_color_identity_subset_pure(0b00010, 0b00110));
    assert!(!is_color_identity_subset_pure(0b10000, 0b00110));
    assert_eq!(offending_color_bits_pure(0b11010, 0b00110), 0b11000);
}

#[test]
fn rule0_banlist_override_precedence_fails_closed_on_conflicts() {
    let std_bans: BTreeSet<u32> = [100, 101, 102].into_iter().collect();
    let allow: BTreeSet<u32> = [101, 102, 200].into_iter().collect();
    let deny: BTreeSet<u32> = [102, 200, 300].into_iter().collect();

    assert_eq!(
        evaluate_card_banlist_override(50, &std_bans, &allow, &deny),
        BanlistOverrideDecision::Legal
    );
    assert_eq!(
        evaluate_card_banlist_override(100, &std_bans, &allow, &deny),
        BanlistOverrideDecision::BannedStandard
    );
    assert_eq!(
        evaluate_card_banlist_override(101, &std_bans, &allow, &deny),
        BanlistOverrideDecision::AllowedAdminOverride
    );
    assert_eq!(
        evaluate_card_banlist_override(300, &std_bans, &allow, &deny),
        BanlistOverrideDecision::BannedAdminOverride
    );

    let conflict = evaluate_card_banlist_override(102, &std_bans, &allow, &deny);
    assert_eq!(conflict, BanlistOverrideDecision::ConflictFailClosed);
    assert!(!is_card_playable_under_override(conflict));

    let direct_conflict = resolve_rule0_banlist_override_pure(BanlistOverrideFlags {
        standard_banned: false,
        admin_allowlisted: true,
        admin_denylisted: true,
    });
    assert_eq!(direct_conflict, BanlistOverrideDecision::ConflictFailClosed);
    assert!(!is_card_playable_under_override(direct_conflict));
}
