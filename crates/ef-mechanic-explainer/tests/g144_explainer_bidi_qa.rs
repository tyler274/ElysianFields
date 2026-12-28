//! G144.18 QA suite for `ef-mechanic-explainer`.
//!
//! Verifies `sanitize_explainer_text_ascii` strips soft hyphens, Arabic letter
//! marks, Mongolian vowel separators, word joiners, bidi overrides/isolates, and
//! raw ASCII control characters while preserving pure-ASCII mana/action badges.

#![forbid(unsafe_code)]

use ef_mechanic_explainer::sanitize_explainer_text_ascii;

#[test]
fn mechanic_explainer_strips_extended_invisible_bidi_and_control_chars() {
    let hostile = "Pay {2}{W\u{202E}} \u{00AD}\u{061C}\u{180E}\u{200B}\u{200F}\u{202A}\u{202E}\u{2060}\u{2066}\u{2069}\u{FEFF}tap\x00\x07\x1b\n\tdone";
    let clean = sanitize_explainer_text_ascii(hostile);
    assert_eq!(clean, "Pay [2][W] tap\n\tdone");
    assert!(clean.is_ascii());
    assert!(!clean.contains('?'));
    assert!(!clean.bytes().any(|b| b == 0x00 || b == 0x07 || b == 0x1b));
}
