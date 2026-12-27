#![forbid(unsafe_code)]
//! Wave G141.62 QA suite for `ef-commander-deck-compiler`.
//!
//! Covers:
//! - 100-card Commander compilation conservation and partner 5-bit CI union
//! - Basic-land unlimited exception vs non-basic singleton uniqueness
//! - Incompatible partner pairs, off-color cards, and invalid commander counts
//! - Deterministic `showcase_deck_compiler` digests and pure-ASCII JSON

use ef_commander_deck_compiler::{
    CompiledSlotEntry, PartnerCiValidationError, PartnerKind, conservation_total_valid_pure,
    is_copy_count_legal_pure, partner_ci_union_pure, partner_pair_allowed, showcase_deck_compiler,
    validate_partner_compilation_conservation,
};

#[test]
fn partner_ci_conservation_singleton_and_basic_land_rules_hold() {
    assert_eq!(partner_ci_union_pure(0b00011, Some(0b01100)), 0b01111);
    assert_eq!(partner_ci_union_pure(0b1111_1111, None), 0b0001_1111);
    assert!(is_copy_count_legal_pure(40, true));
    assert!(is_copy_count_legal_pure(1, false));
    assert!(!is_copy_count_legal_pure(2, false));
    assert!(conservation_total_valid_pure(1, 35, 64));
    assert!(conservation_total_valid_pure(2, 34, 64));
    assert!(!conservation_total_valid_pure(0, 36, 64));
    assert!(!conservation_total_valid_pure(3, 33, 64));
    assert!(!conservation_total_valid_pure(1, usize::MAX, 1));

    assert!(partner_pair_allowed(
        &PartnerKind::Partner,
        &PartnerKind::Partner
    ));
    assert!(partner_pair_allowed(
        &PartnerKind::ChooseABackground,
        &PartnerKind::Background
    ));
    assert!(!partner_pair_allowed(
        &PartnerKind::Partner,
        &PartnerKind::Background
    ));
    assert!(!partner_pair_allowed(
        &PartnerKind::PartnerWith("".to_owned()),
        &PartnerKind::PartnerWith("B".to_owned())
    ));

    // Valid 100-card Partner deck (2 commanders + 34 basic Plains + 64 unique non-basics).
    let mut entries = vec![
        CompiledSlotEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: 0b00011, // WU
            is_basic_land: false,
            is_commander: true,
        },
        CompiledSlotEntry {
            card_id: 2,
            quantity: 1,
            color_identity_mask: 0b00100, // B
            is_basic_land: false,
            is_commander: true,
        },
        CompiledSlotEntry {
            card_id: 3,
            quantity: 34,
            color_identity_mask: 0b00001, // W
            is_basic_land: true,
            is_commander: false,
        },
    ];
    for id in 10..74u32 {
        entries.push(CompiledSlotEntry {
            card_id: id,
            quantity: 1,
            color_identity_mask: 0b00010, // U
            is_basic_land: false,
            is_commander: false,
        });
    }

    let ok = validate_partner_compilation_conservation(
        &entries,
        Some((&PartnerKind::Partner, &PartnerKind::Partner)),
    )
    .expect("valid 100-card partner deck");
    assert_eq!(ok.commander_count, 2);
    assert_eq!(ok.basic_land_count, 34);
    assert_eq!(ok.non_basic_count, 64);
    assert_eq!(ok.total_cards, 100);
    assert_eq!(ok.combined_ci_mask, 0b00111);

    // Missing partner pairing fails closed.
    assert!(matches!(
        validate_partner_compilation_conservation(&entries, None),
        Err(PartnerCiValidationError::PartnerIncompatible { .. })
    ));

    // Off-color card (Green = 0b10000) fails closed.
    let mut off_color = entries.clone();
    off_color.last_mut().expect("last").color_identity_mask = 0b10000;
    assert!(matches!(
        validate_partner_compilation_conservation(
            &off_color,
            Some((&PartnerKind::Partner, &PartnerKind::Partner)),
        ),
        Err(PartnerCiValidationError::ColorIdentityViolation {
            offending_mask: 0b10000,
            ..
        })
    ));

    // Duplicate non-basic fails closed.
    let mut dup = entries.clone();
    dup[3].quantity = 2;
    dup[2].quantity = 33;
    assert!(matches!(
        validate_partner_compilation_conservation(
            &dup,
            Some((&PartnerKind::Partner, &PartnerKind::Partner)),
        ),
        Err(PartnerCiValidationError::NonBasicSingletonViolation { copies: 2, .. })
    ));

    // Wrong total card count fails closed.
    let mut short = entries;
    short[2].quantity = 33;
    assert!(matches!(
        validate_partner_compilation_conservation(
            &short,
            Some((&PartnerKind::Partner, &PartnerKind::Partner)),
        ),
        Err(PartnerCiValidationError::InvalidTotalCards {
            total: 99,
            expected: 100,
        })
    ));
}

#[test]
fn offline_deck_compiler_showcase_is_deterministic_and_ascii() {
    let run_a = showcase_deck_compiler();
    let run_b = showcase_deck_compiler();
    assert_eq!(run_a, run_b);

    let json = serde_json::to_string(&run_a).expect("serialize showcase");
    assert!(json.is_ascii());
}
