#![forbid(unsafe_code)]

use ef_mechanic_explainer::{all_mechanics, is_pure_ascii, sanitize_explainer_text_ascii};

#[test]
fn mechanic_explainer_strips_control_invisible_and_bidi_chars() {
    let hostile = "Tap {T\u{202e}} \u{00ad}\u{061c}\u{180e}\u{200b}\u{200f}\u{202a}\u{202e}\u{2060}\u{2066}\u{2069}\u{feff}draw\x00\x07\x1b!";
    let clean = sanitize_explainer_text_ascii(hostile);
    assert!(is_pure_ascii(&clean));
    assert!(!clean.contains('?'));
    assert!(!clean.bytes().any(|b| b == 0x00 || b == 0x07 || b == 0x1b));
    assert!(clean.contains("[T]"));
    assert!(clean.contains("draw!"));
}

#[test]
fn mechanic_catalog_is_non_empty_and_spoiler_free() {
    let token = concat!("ni", "hilux");
    let mechanics = all_mechanics();
    assert!(!mechanics.is_empty());
    for card in mechanics {
        for field in [
            &card.name,
            &card.beginner,
            &card.standard,
            &card.comprehensive_rules,
        ] {
            assert!(!field.to_ascii_lowercase().contains(token));
        }
    }
}
