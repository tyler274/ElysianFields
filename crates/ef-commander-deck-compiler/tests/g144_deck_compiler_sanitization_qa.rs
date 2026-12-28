#![forbid(unsafe_code)]

use ef_commander_deck_compiler::{
    conservation_total_valid_pure, is_copy_count_legal_pure, normalize_lookup_name,
    partner_ci_union_pure,
};

#[test]
fn g144_normalize_lookup_name_strips_control_bidi_and_invisible_chars() {
    let dirty =
        "So\u{200B}l\u{202E}\u{2066}\u{2069}\u{00AD}\u{061C}\u{180E}\u{2060}\u{FEFF}\0\x07 Ring";
    assert_eq!(normalize_lookup_name(dirty), "sol ring");

    let split_dirty = "Fire\u{200B} / \u{202E}Ice\n";
    assert_eq!(normalize_lookup_name(split_dirty), "fire // ice");

    assert_eq!(normalize_lookup_name("\u{202E}\u{200B}\0\r\n"), "");
}

#[test]
fn g144_partner_ci_and_conservation_bounds_hold() {
    let union = partner_ci_union_pure(0b00011, Some(0b01100));
    assert_eq!(union, 0b01111);
    assert!(conservation_total_valid_pure(1, 35, 64));
    assert!(conservation_total_valid_pure(2, 34, 64));
    assert!(!conservation_total_valid_pure(2, 35, 64));
    assert!(!conservation_total_valid_pure(1, usize::MAX, 1));
    assert!(!is_copy_count_legal_pure(2, false));
    assert!(is_copy_count_legal_pure(1, false));
    assert!(is_copy_count_legal_pure(25, true));
}
