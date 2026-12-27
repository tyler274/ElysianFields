//! Integration tests for
//! `ef_commander_deck_compiler::partner_ci_and_basic_land_bounds`.

use ef_commander_deck_compiler::{
    CompiledSlotEntry, PARTNER_CI_BASIC_KANI_HARNESS_COUNT, PartnerCiValidationError, PartnerKind,
    conservation_total_valid_pure, is_copy_count_legal_pure, partner_ci_union_pure,
    validate_partner_compilation_conservation,
};

fn build_partner_simic_deck() -> Vec<CompiledSlotEntry> {
    let mut entries = vec![
        // Partner 1: Blue (0b00010)
        CompiledSlotEntry {
            card_id: 1,
            quantity: 1,
            color_identity_mask: 0b00010,
            is_basic_land: false,
            is_commander: true,
        },
        // Partner 2: Green (0b10000)
        CompiledSlotEntry {
            card_id: 2,
            quantity: 1,
            color_identity_mask: 0b10000,
            is_basic_land: false,
            is_commander: true,
        },
        // 38 basic Islands & Forests (unlimited basic land exception)
        CompiledSlotEntry {
            card_id: 3,
            quantity: 19,
            color_identity_mask: 0b00010,
            is_basic_land: true,
            is_commander: false,
        },
        CompiledSlotEntry {
            card_id: 4,
            quantity: 19,
            color_identity_mask: 0b10000,
            is_basic_land: true,
            is_commander: false,
        },
    ];
    // 60 unique non-basic U/G/colorless cards (2 + 38 + 60 = 100)
    for id in 10..70u32 {
        entries.push(CompiledSlotEntry {
            card_id: id,
            quantity: 1,
            color_identity_mask: if id % 2 == 0 { 0b10010 } else { 0b00000 },
            is_basic_land: false,
            is_commander: false,
        });
    }
    entries
}

#[test]
fn partner_ci_union_and_100_card_compilation_conservation() {
    assert_eq!(PARTNER_CI_BASIC_KANI_HARNESS_COUNT, 2);
    assert_eq!(partner_ci_union_pure(0b00010, Some(0b10000)), 0b10010);
    assert_eq!(partner_ci_union_pure(0b10000, Some(0b00010)), 0b10010);
    assert_eq!(partner_ci_union_pure(0b00010, None), 0b00010);
    assert!(is_copy_count_legal_pure(38, true));
    assert!(!is_copy_count_legal_pure(2, false));
    assert!(conservation_total_valid_pure(2, 38, 60));
    assert!(!conservation_total_valid_pure(2, 38, 59));

    let deck = build_partner_simic_deck();
    let summary = validate_partner_compilation_conservation(
        &deck,
        Some((&PartnerKind::Partner, &PartnerKind::Partner)),
    )
    .expect("valid 100-card partner Simic deck");
    assert_eq!(summary.commander_count, 2);
    assert_eq!(summary.basic_land_count, 38);
    assert_eq!(summary.non_basic_count, 60);
    assert_eq!(summary.total_cards, 100);
    assert_eq!(summary.combined_ci_mask, 0b10010);

    // Incompatible partner pairing rejected.
    assert!(matches!(
        validate_partner_compilation_conservation(
            &deck,
            Some((&PartnerKind::None, &PartnerKind::Partner)),
        ),
        Err(PartnerCiValidationError::PartnerIncompatible { .. })
    ));

    // Non-basic duplicate rejected.
    let mut dup = deck.clone();
    dup[4].quantity = 2;
    dup.pop();
    assert!(matches!(
        validate_partner_compilation_conservation(
            &dup,
            Some((&PartnerKind::Partner, &PartnerKind::Partner)),
        ),
        Err(PartnerCiValidationError::NonBasicSingletonViolation {
            card_id: 10,
            copies: 2
        })
    ));

    // Out-of-union Red pip (0b01000) rejected.
    let mut bad_ci = deck;
    bad_ci[4].color_identity_mask = 0b01010;
    assert!(matches!(
        validate_partner_compilation_conservation(
            &bad_ci,
            Some((&PartnerKind::Partner, &PartnerKind::Partner)),
        ),
        Err(PartnerCiValidationError::ColorIdentityViolation {
            card_id: 10,
            offending_mask: 0b01000
        })
    ));
}
