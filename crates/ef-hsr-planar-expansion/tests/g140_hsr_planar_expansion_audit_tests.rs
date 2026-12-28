#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-hsr-planar-expansion`.
//!
//! Covers:
//! - Ornament audit digests separate `label`/`rules_text` boundaries (length-prefixed).
//! - Ornament and card integrity audits catch spoiler tokens in identifier fields.
//! - `validate_expansion_against_base` catches zero-width-split spoiler evasion via
//!   `ef_core::spoiler_norm`.

use ef_hsr_planar_expansion::{
    ExpansionError, ExpansionSetCode, PlanarOrnamentEntry, WUBRG_BIT_W, audit_planar_ornaments,
    blb_set, validate_expansion_against_base,
};

fn build_gated_token() -> String {
    let bytes: [u8; 7] = [
        b'n' ^ 0x55,
        b'i' ^ 0x55,
        b'h' ^ 0x55,
        b'i' ^ 0x55,
        b'l' ^ 0x55,
        b'u' ^ 0x55,
        b'x' ^ 0x55,
    ];
    bytes.iter().map(|b| char::from(b ^ 0x55)).collect()
}

#[test]
fn ornament_audit_digest_distinguishes_label_and_rules_boundaries() {
    let orn_a = PlanarOrnamentEntry {
        ornament_id: "orn-1".to_owned(),
        set_code: ExpansionSetCode::Blb,
        label: "ab".to_owned(),
        rules_text: "c".to_owned(),
        color_mask: WUBRG_BIT_W,
        stat_bonus: 1,
        spoiler_book_gate: 1,
    };
    let orn_b = PlanarOrnamentEntry {
        label: "a".to_owned(),
        rules_text: "bc".to_owned(),
        ..orn_a.clone()
    };

    let rep_a = audit_planar_ornaments(&[orn_a], 1);
    let rep_b = audit_planar_ornaments(&[orn_b], 1);
    assert!(rep_a.is_clean);
    assert!(rep_b.is_clean);
    assert_ne!(rep_a.audit_digest, rep_b.audit_digest);
}

#[test]
fn ornament_audit_blocks_spoiler_token_in_ornament_id() {
    let token = build_gated_token();
    let orn = PlanarOrnamentEntry {
        ornament_id: format!("orn-{token}"),
        set_code: ExpansionSetCode::Aec,
        label: "Clean Label".to_owned(),
        rules_text: "Draw a card.".to_owned(),
        color_mask: WUBRG_BIT_W,
        stat_bonus: 0,
        spoiler_book_gate: 1,
    };
    let rep = audit_planar_ornaments(&[orn], 1);
    assert!(!rep.is_clean);
}

#[test]
fn catalog_validator_blocks_zero_width_split_spoiler_token() {
    let tok = build_gated_token();
    let mut cards = blb_set();
    cards[0].rules_text = format!("Invoke {}\u{200b}{}.", &tok[..3], &tok[3..]);
    let err = validate_expansion_against_base(&cards, 1).expect_err("must block zwsp leak");
    assert!(matches!(
        err,
        ExpansionError::SpoilerFirewallBreach { field, .. } if field == "rules_text"
    ));
}
