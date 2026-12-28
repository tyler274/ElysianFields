//! Integration QA tests for `ef-format-ruleset-engine` covering built-in
//! format legality checks, color-identity bitmask math, exhaustive Rule-0
//! admin banlist override resolution, four-seat parity gates, and deterministic
//! showcase digests.

#![forbid(unsafe_code)]

use ef_format_ruleset_engine::{
    BanlistOverrideDecision, BanlistOverrideFlags, COMMANDER_EXACT_DECK_SIZE,
    CUSTOM_BANLIST_CI_KANI_HARNESS_COUNT, DecklistVisibility, FormatId,
    FormatRulesetEngineShowcase, OverridePairFlags, RULE0_PARITY_KANI_HARNESS_COUNT,
    Rule0ParityError, SeatRulesetParityView, WUBRG_COLOR_MASK_MAX, all_builtin_rulesets,
    apply_override_pair_checked, ascii_safe_display_text, builtin_ruleset,
    canonicalize_rule0_overrides, compute_canonical_ruleset_parity_hash,
    is_card_playable_under_override, is_color_identity_subset_pure, normalize_card_name,
    normalize_wubrg_mask_pure, offending_color_bits_pure, order_independent_pair_hash,
    resolve_rule0_banlist_override_pure, run_format_ruleset_engine_showcase,
    run_format_ruleset_engine_showcase_json, verify_four_seat_ruleset_parity,
};

#[test]
fn builtin_formats_normalize_names_and_color_identity_bounds() {
    const {
        assert!(CUSTOM_BANLIST_CI_KANI_HARNESS_COUNT == 2);
        assert!(RULE0_PARITY_KANI_HARNESS_COUNT == 2);
        assert!(COMMANDER_EXACT_DECK_SIZE == 100);
        assert!(WUBRG_COLOR_MASK_MAX == 0x1F);
    }

    let builtins = all_builtin_rulesets();
    assert!(!builtins.is_empty());
    for ruleset in builtins {
        let fetched = builtin_ruleset(ruleset.format_id);
        assert_eq!(fetched.format_id, ruleset.format_id);
        assert!(ascii_safe_display_text(&ruleset.display_name).is_ascii());
    }

    assert_eq!(normalize_card_name("  Sol Ring  "), "sol ring");
    assert_eq!(normalize_card_name("SOL RING"), "sol ring");

    for raw in [0u8, 0x05, 0x1F, 0x3F, 0xFF] {
        let norm = normalize_wubrg_mask_pure(raw);
        assert!(norm <= WUBRG_COLOR_MASK_MAX);
        assert_eq!(normalize_wubrg_mask_pure(norm), norm);
    }
    for card_mask in 0u8..=WUBRG_COLOR_MASK_MAX {
        assert!(is_color_identity_subset_pure(
            card_mask,
            WUBRG_COLOR_MASK_MAX
        ));
        assert_eq!(
            offending_color_bits_pure(card_mask, WUBRG_COLOR_MASK_MAX),
            0
        );
        assert!(is_color_identity_subset_pure(0, card_mask));
        let off = offending_color_bits_pure(card_mask, 0b00101);
        assert_eq!(off == 0, is_color_identity_subset_pure(card_mask, 0b00101));
    }
}

#[test]
fn admin_banlist_override_matrix_and_four_seat_parity_gate() {
    for standard_banned in [false, true] {
        for admin_allowlisted in [false, true] {
            for admin_denylisted in [false, true] {
                let decision = resolve_rule0_banlist_override_pure(BanlistOverrideFlags {
                    standard_banned,
                    admin_allowlisted,
                    admin_denylisted,
                });
                if admin_allowlisted && admin_denylisted {
                    assert_eq!(decision, BanlistOverrideDecision::ConflictFailClosed);
                    assert!(!is_card_playable_under_override(decision));
                } else if admin_denylisted {
                    assert_eq!(decision, BanlistOverrideDecision::BannedAdminOverride);
                    assert!(!is_card_playable_under_override(decision));
                } else if admin_allowlisted {
                    assert_eq!(decision, BanlistOverrideDecision::AllowedAdminOverride);
                    assert!(is_card_playable_under_override(decision));
                } else if standard_banned {
                    assert_eq!(decision, BanlistOverrideDecision::BannedStandard);
                    assert!(!is_card_playable_under_override(decision));
                } else {
                    assert_eq!(decision, BanlistOverrideDecision::Legal);
                    assert!(is_card_playable_under_override(decision));
                }
            }
        }
    }

    assert!(
        apply_override_pair_checked(
            OverridePairFlags {
                ban: true,
                unban: false
            },
            OverridePairFlags {
                ban: false,
                unban: true
            }
        )
        .is_err()
    );
    assert!(
        apply_override_pair_checked(
            OverridePairFlags {
                ban: true,
                unban: false
            },
            OverridePairFlags {
                ban: true,
                unban: false
            }
        )
        .is_ok()
    );
    assert_eq!(
        order_independent_pair_hash(123, 456),
        order_independent_pair_hash(456, 123)
    );

    let ov = canonicalize_rule0_overrides(&["Sol Ring"], &["Mana Crypt"]).expect("overrides");
    let h = compute_canonical_ruleset_parity_hash(
        FormatId::Commander,
        DecklistVisibility::Closed,
        false,
        &ov,
    );
    let pod = [0u8, 1, 2, 3].map(|seat_index| SeatRulesetParityView {
        seat_index,
        format: FormatId::Commander,
        visibility: DecklistVisibility::Closed,
        ruleset_hash: h,
    });
    assert_eq!(verify_four_seat_ruleset_parity(&pod), Ok(h));

    let mut bad = pod;
    bad[3].ruleset_hash = h ^ 0xFF;
    assert_eq!(
        verify_four_seat_ruleset_parity(&bad),
        Err(Rule0ParityError::HashMismatch {
            seat_index: 3,
            expected: h,
            actual: h ^ 0xFF,
        })
    );
}

#[test]
fn ruleset_engine_showcase_and_json_roundtrip_determinism() {
    let a = run_format_ruleset_engine_showcase();
    let b = run_format_ruleset_engine_showcase();
    assert_eq!(a, b);
    assert_eq!(a.formats.len(), a.builtin_format_count);
    assert_ne!(a.base_commander_hash, a.rule0_commander_hash);

    let json = run_format_ruleset_engine_showcase_json();
    assert!(json.is_ascii());
    let decoded: FormatRulesetEngineShowcase =
        serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded.base_commander_hash, a.base_commander_hash);
    assert_eq!(decoded.rule0_commander_hash, a.rule0_commander_hash);
}
