#![forbid(unsafe_code)]
//! Integration tests for planar expansion catalog integrity, bounded stats,
//! 5-bit WUBRG validation, Spoiler Firewall checks, and order-independent digests.

use ef_hsr_planar_expansion::{
    ExpansionSetCode, PLANAR_AUDIT_KANI_HARNESS_COUNT, PlanarIntegrityViolation,
    PlanarOrnamentEntry, WUBRG_BIT_B, WUBRG_BIT_G, WUBRG_BIT_R, WUBRG_BIT_U, WUBRG_BIT_W,
    WUBRG_MASK_ALL, audit_planar_expansion_catalog, audit_planar_ornaments,
    build_hsr_planar_expansion, color_identity_code_to_mask, is_bounded_card_stats,
    is_valid_wubrg_mask, scrub_planar_text,
};

fn build_gated_test_token() -> String {
    // Construct token at runtime with XOR mask so no literal appears in source.
    let encoded: [u8; 7] = [
        b'n' ^ 0x55,
        b'i' ^ 0x55,
        b'h' ^ 0x55,
        b'i' ^ 0x55,
        b'l' ^ 0x55,
        b'u' ^ 0x55,
        b'x' ^ 0x55,
    ];
    encoded.iter().map(|b| char::from(b ^ 0x55)).collect()
}

#[test]
fn canonical_sixty_card_planar_expansion_passes_integrity_audit_and_is_order_independent() {
    assert_eq!(PLANAR_AUDIT_KANI_HARNESS_COUNT, 2);
    let cards = build_hsr_planar_expansion();
    let report = audit_planar_expansion_catalog(&cards, 4);
    assert!(report.is_clean, "violations={:?}", report.violations);
    assert_eq!(report.total_cards, 60);
    assert_eq!(report.unique_card_ids, 60);
    assert_eq!(report.unique_set_codes, 4);
    assert!(report.violations.is_empty());
    assert_eq!(report.audit_digest_hex.len(), 16);

    let mut reversed = cards;
    reversed.reverse();
    let rev_report = audit_planar_expansion_catalog(&reversed, 4);
    assert_eq!(report.audit_digest, rev_report.audit_digest);
    assert_eq!(report.audit_digest_hex, rev_report.audit_digest_hex);
}

#[test]
fn catalog_audit_catches_duplicates_bounds_prefix_and_confusable_spoiler_breaches() {
    let mut cards = build_hsr_planar_expansion();
    // Duplicate card_id + mismatched prefix.
    cards[1].card_id = cards[0].card_id.clone();
    cards[2].card_id = "bad-999".to_owned();
    // Out-of-range book gate.
    cards[3].spoiler_book_gate = 9;
    // Confusable zero-width spoiler breach in Book 4 rules text.
    let token = build_gated_test_token();
    let mut chars = token.chars();
    let first = chars.next().expect("non-empty token");
    let rest: String = chars.collect();
    cards[4].rules_text = format!("Invoke {first}\u{200b}{rest} for 0.");

    let report = audit_planar_expansion_catalog(&cards, 4);
    assert!(!report.is_clean);
    assert!(report.violations.iter().any(|v| matches!(
        v,
        PlanarIntegrityViolation::DuplicateCardId { card_id } if card_id == "blb-001"
    )));
    assert!(report.violations.iter().any(|v| matches!(
        v,
        PlanarIntegrityViolation::SetPrefixMismatch { card_id, .. } if card_id == "bad-999"
    )));
    assert!(report.violations.iter().any(|v| matches!(
        v,
        PlanarIntegrityViolation::OutOfBoundsStat { entry_id, field, .. }
            if entry_id == "blb-004" && field == "spoiler_book_gate"
    )));
    assert!(report.violations.iter().any(|v| matches!(
        v,
        PlanarIntegrityViolation::SpoilerFirewallBreach { entry_id, field }
            if entry_id == "blb-005" && field == "rules_text"
    )));

    let (scrubbed, changed) = scrub_planar_text(&cards[4].rules_text, 4);
    assert!(changed);
    assert!(!scrubbed.contains(&rest));
}

#[test]
fn wubrg_masks_and_ornament_audit_enforce_uniqueness_bounds_and_order_independence() {
    assert_eq!(color_identity_code_to_mask("C"), Some(0));
    assert_eq!(
        color_identity_code_to_mask("WUBRG"),
        Some(WUBRG_BIT_W | WUBRG_BIT_U | WUBRG_BIT_B | WUBRG_BIT_R | WUBRG_BIT_G)
    );
    assert_eq!(color_identity_code_to_mask("WX"), None);
    assert!(is_valid_wubrg_mask(WUBRG_MASK_ALL));
    assert!(!is_valid_wubrg_mask(0b10_0000));
    assert!(is_bounded_card_stats(5, 2, WUBRG_BIT_U | WUBRG_BIT_W));
    assert!(!is_bounded_card_stats(21, 2, WUBRG_BIT_U));
    assert!(!is_bounded_card_stats(3, 0, WUBRG_BIT_U));

    let orn_a = PlanarOrnamentEntry {
        ornament_id: "orn-001".to_owned(),
        set_code: ExpansionSetCode::Blb,
        label: "Belobog Crest".to_owned(),
        rules_text: "Equipped creature gains +1/+1.".to_owned(),
        color_mask: WUBRG_BIT_W | WUBRG_BIT_R,
        stat_bonus: 2,
        spoiler_book_gate: 1,
    };
    let orn_b = PlanarOrnamentEntry {
        ornament_id: "orn-002".to_owned(),
        set_code: ExpansionSetCode::Xza,
        label: "Luofu Compass".to_owned(),
        rules_text: "Scry 1 at upkeep.".to_owned(),
        color_mask: WUBRG_BIT_U,
        stat_bonus: 1,
        spoiler_book_gate: 2,
    };
    let r1 = audit_planar_ornaments(&[orn_a.clone(), orn_b.clone()], 4);
    let r2 = audit_planar_ornaments(&[orn_b, orn_a.clone()], 4);
    assert!(r1.is_clean);
    assert_eq!(r1.audit_digest, r2.audit_digest);

    let bad = PlanarOrnamentEntry {
        ornament_id: "orn-001".to_owned(),
        color_mask: 0b100_0000,
        stat_bonus: 42,
        ..orn_a
    };
    let bad_report = audit_planar_ornaments(&[bad.clone(), bad], 4);
    assert!(!bad_report.is_clean);
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::DuplicateOrnamentId { .. }))
    );
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::InvalidColorIdentity { .. }))
    );
    assert!(
        bad_report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::OutOfBoundsStat { .. }))
    );
}
