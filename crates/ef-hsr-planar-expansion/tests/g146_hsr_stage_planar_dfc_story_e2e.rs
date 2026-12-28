//! G146.51 E2E tests for `ef-hsr-planar-expansion`.
//!
//! Covers control/invisible/bidi detection on planar card and ornament audits,
//! Book 1-4B Spoiler Firewall blocking leetspeak/combining/homoglyph/bidi
//! obfuscations, and order-independent catalog digest determinism.

#![forbid(unsafe_code)]

use ef_hsr_planar_expansion::{
    ExpansionSetCode, PlanarIntegrityViolation, PlanarOrnamentEntry,
    audit_planar_expansion_catalog, audit_planar_ornaments, build_hsr_planar_expansion,
    scrub_planar_text,
};

#[test]
fn planar_audit_detects_control_chars_and_obfuscated_spoilers() {
    let cards = build_hsr_planar_expansion();
    let r1 = audit_planar_expansion_catalog(&cards, 1);
    assert!(r1.is_clean, "violations: {:?}", r1.violations);

    let mut reversed = cards.clone();
    reversed.reverse();
    let r2 = audit_planar_expansion_catalog(&reversed, 1);
    assert_eq!(r1.audit_digest, r2.audit_digest);

    let mut ctrl_cards = cards;
    ctrl_cards[0].rules_text = "Draw\x07 a card.".to_owned();
    let ctrl_report = audit_planar_expansion_catalog(&ctrl_cards, 1);
    assert!(!ctrl_report.is_clean);
    assert!(ctrl_report.violations.iter().any(|v| matches!(
        v,
        PlanarIntegrityViolation::ControlOrInvisibleField { field, .. } if field == "rules_text"
    )));

    let orn_bad = vec![
        PlanarOrnamentEntry {
            ornament_id: "orn-ctrl".to_owned(),
            set_code: ExpansionSetCode::Blb,
            label: "Bad\x1bLabel".to_owned(),
            rules_text: "Clean text".to_owned(),
            color_mask: 0b00011,
            stat_bonus: 1,
            spoiler_book_gate: 1,
        },
        PlanarOrnamentEntry {
            ornament_id: "orn-spoiler".to_owned(),
            set_code: ExpansionSetCode::Xza,
            label: "Vault Sigil".to_owned(),
            rules_text: "n1\u{0301}h\u{200B}il\u{202E}ux".to_owned(),
            color_mask: 0b00100,
            stat_bonus: 0,
            spoiler_book_gate: 2,
        },
    ];
    let orn_report = audit_planar_ornaments(&orn_bad, 1);
    assert!(!orn_report.is_clean);
    assert!(orn_report.violations.iter().any(|v| matches!(
        v,
        PlanarIntegrityViolation::ControlOrInvisibleField { entry_id, .. } if entry_id == "orn-ctrl"
    )));
    assert!(orn_report.violations.iter().any(|v| matches!(
        v,
        PlanarIntegrityViolation::SpoilerFirewallBreach { entry_id, .. } if entry_id == "orn-spoiler"
    )));

    let (_, scrubbed_early) = scrub_planar_text(
        "\u{1D40D}\u{1D422}\u{1D421}\u{1D422}\u{1D425}\u{1D42E}\u{1D431}",
        4,
    );
    assert!(scrubbed_early);
    let (_, scrubbed_late) = scrub_planar_text(concat!("ni", "hi", "lux"), 5);
    assert!(!scrubbed_late);
}
