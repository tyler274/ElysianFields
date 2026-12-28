#![forbid(unsafe_code)]

use ef_format_ruleset_engine::{
    BanlistOverrideDecision, BanlistOverrideFlags, COMMANDER_EXACT_DECK_SIZE,
    CommanderDeckCardEntry, CommanderValidationError, WUBRG_COLOR_MASK_MAX, all_builtin_rulesets,
    is_card_playable_under_override, is_color_identity_subset_pure, offending_color_bits_pure,
    resolve_rule0_banlist_override_pure, run_format_ruleset_engine_showcase,
    validate_commander_100_singleton_and_ci,
};

#[test]
fn banlist_override_precedence_and_wubrg_ci_fail_closed() {
    for standard_banned in [false, true] {
        for admin_allowlisted in [false, true] {
            for admin_denylisted in [false, true] {
                let d = resolve_rule0_banlist_override_pure(BanlistOverrideFlags {
                    standard_banned,
                    admin_allowlisted,
                    admin_denylisted,
                });
                let expected = if admin_allowlisted && admin_denylisted {
                    BanlistOverrideDecision::ConflictFailClosed
                } else if admin_denylisted {
                    BanlistOverrideDecision::BannedAdminOverride
                } else if admin_allowlisted {
                    BanlistOverrideDecision::AllowedAdminOverride
                } else if standard_banned {
                    BanlistOverrideDecision::BannedStandard
                } else {
                    BanlistOverrideDecision::Legal
                };
                assert_eq!(d, expected);
                assert_eq!(
                    is_card_playable_under_override(d),
                    matches!(
                        d,
                        BanlistOverrideDecision::Legal
                            | BanlistOverrideDecision::AllowedAdminOverride
                    )
                );
            }
        }
    }

    assert!(is_color_identity_subset_pure(0, WUBRG_COLOR_MASK_MAX));
    assert_eq!(offending_color_bits_pure(0b00110, 0b00010), 0b00100);
    assert!(!is_color_identity_subset_pure(0b00110, 0b00010));
}

#[test]
fn format_ruleset_showcase_and_commander_100_validation_are_deterministic() {
    assert!(!all_builtin_rulesets().is_empty());

    let a = run_format_ruleset_engine_showcase();
    let b = run_format_ruleset_engine_showcase();
    assert_eq!(a, b);
    assert!(serde_json::to_string(&a).expect("json").is_ascii());

    let no_cmdr = [CommanderDeckCardEntry {
        card_id: 1,
        quantity: 100,
        color_identity_mask: 0,
        is_basic_land: true,
        is_commander: false,
    }];
    assert_eq!(
        validate_commander_100_singleton_and_ci(&no_cmdr),
        Err(CommanderValidationError::InvalidCommanderCount { count: 0 })
    );

    let short = [CommanderDeckCardEntry {
        card_id: 1,
        quantity: 1,
        color_identity_mask: 0b00001,
        is_basic_land: false,
        is_commander: true,
    }];
    assert_eq!(
        validate_commander_100_singleton_and_ci(&short),
        Err(CommanderValidationError::InvalidDeckSize {
            total: 1,
            expected: COMMANDER_EXACT_DECK_SIZE,
        })
    );

    let valid = [
        CommanderDeckCardEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: 0b00001,
            is_basic_land: false,
            is_commander: true,
        },
        CommanderDeckCardEntry {
            card_id: 2,
            quantity: 99,
            color_identity_mask: 0b00001,
            is_basic_land: true,
            is_commander: false,
        },
    ];
    assert_eq!(validate_commander_100_singleton_and_ci(&valid), Ok(0b00001));
}
