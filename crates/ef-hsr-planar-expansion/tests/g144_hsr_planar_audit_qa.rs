#![forbid(unsafe_code)]
//! Audit QA tests for `ef-hsr-planar-expansion` Book 1-4B Spoiler Firewall,
//! WUBRG mask/stat bounds, and order-independent catalog digests.

use ef_hsr_planar_expansion::{
    ExpansionSetCode, MAX_BOUNDED_MANA_VALUE, MAX_ORNAMENT_STAT_ABS, PlanarIntegrityViolation,
    PlanarOrnamentEntry, WUBRG_MASK_ALL, audit_planar_expansion_catalog, audit_planar_ornaments,
    build_hsr_planar_expansion, color_identity_code_to_mask, is_bounded_card_stats,
    is_valid_wubrg_mask, scrub_planar_text,
};

#[test]
fn planar_expansion_catalog_passes_audit_and_digest_is_order_independent() {
    let cards = build_hsr_planar_expansion();
    assert!(!cards.is_empty());
    let report = audit_planar_expansion_catalog(&cards, 1);
    assert!(
        report.is_clean,
        "expected clean planar catalog, got violations: {:?}",
        report.violations
    );

    let mut reversed = cards;
    reversed.reverse();
    let rev_report = audit_planar_expansion_catalog(&reversed, 1);
    assert_eq!(report.audit_digest, rev_report.audit_digest);
    assert_eq!(report.audit_digest_hex, rev_report.audit_digest_hex);

    assert!(is_valid_wubrg_mask(WUBRG_MASK_ALL));
    assert!(!is_valid_wubrg_mask(WUBRG_MASK_ALL + 1));
    assert_eq!(color_identity_code_to_mask("Z"), None);
    assert!(is_bounded_card_stats(
        MAX_BOUNDED_MANA_VALUE,
        1,
        WUBRG_MASK_ALL
    ));
    assert!(!is_bounded_card_stats(MAX_BOUNDED_MANA_VALUE + 1, 1, 0));
    assert!(!is_bounded_card_stats(1, 0, 0));
    assert!(!is_bounded_card_stats(1, 5, 0));
}

#[test]
fn planar_ornament_audit_catches_obfuscated_spoiler_and_bad_bounds() {
    let gated = format!("ni{}hilux", "\u{200B}");
    let (_, scrubbed) = scrub_planar_text(&gated, 1);
    assert!(scrubbed);

    let bad = vec![PlanarOrnamentEntry {
        ornament_id: "orn-bad".to_owned(),
        set_code: ExpansionSetCode::Blb,
        label: "Test Ornament".to_owned(),
        rules_text: gated,
        color_mask: 0x20,
        stat_bonus: MAX_ORNAMENT_STAT_ABS + 1,
        spoiler_book_gate: 0,
    }];
    let report = audit_planar_ornaments(&bad, 1);
    assert!(!report.is_clean);
    assert!(
        report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::SpoilerFirewallBreach { .. }))
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::InvalidColorIdentity { .. }))
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| matches!(v, PlanarIntegrityViolation::OutOfBoundsStat { .. }))
    );
}
