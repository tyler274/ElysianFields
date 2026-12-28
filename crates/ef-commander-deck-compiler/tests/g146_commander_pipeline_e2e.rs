//! G146.50 E2E QA suite for `ef-commander-deck-compiler`:
//! - Control, invisible, and bidi stripping in `normalize_lookup_name`
//! - Partner color-identity union and deck conservation bounds

#![forbid(unsafe_code)]

use ef_commander_deck_compiler::{
    conservation_total_valid_pure, is_copy_count_legal_pure, normalize_lookup_name,
    partner_ci_union_pure,
};

#[test]
fn lookup_name_sanitization_and_partner_ci_conservation_hold() {
    let dirty = "So\u{200b}l\u{202e}\u{00ad}\u{061c}\u{180e}\u{feff}\u{0085}\0 Ring";
    assert_eq!(normalize_lookup_name(dirty), "sol ring");
    assert_eq!(normalize_lookup_name("\u{200b}\u{202e}\u{0085}"), "");

    assert_eq!(partner_ci_union_pure(0b00011, Some(0b10100)), 0b10111);
    assert!(conservation_total_valid_pure(2, 34, 64));
    assert!(!conservation_total_valid_pure(2, usize::MAX, 1));
    assert!(!is_copy_count_legal_pure(2, false));
    assert!(is_copy_count_legal_pure(30, true));
}
