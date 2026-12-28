//! G144.18 QA suite for `ef-card-renderer-core`.
//!
//! Verifies `sanitize_card_text_ascii` strips bidi overrides (RLO/LRO/isolates),
//! soft hyphens, word joiners, and raw ASCII control characters (preserving
//! `\n`, `\r`, `\t`), and verifies `RectBps` / hover fit bounds remain pure ASCII.

#![forbid(unsafe_code)]

use ef_card_renderer_core::{
    BPS_SCALE, RectBps, build_hover_card_fit_summary, sanitize_card_text_ascii,
};

#[test]
fn card_text_ascii_strips_bidi_invisible_and_control_chars() {
    let hostile = "Sol\u{00AD}\u{061C}\u{180E}\u{200B}\u{200E}\u{202A}\u{202E}\u{2060}\u{2066}\u{2069}\u{FEFF} Ring\x00\x07\x1b\n\t\"Tap\"";
    let clean = sanitize_card_text_ascii(hostile);
    assert_eq!(clean, "Sol Ring\n\t\"Tap\"");
    assert!(clean.is_ascii());
    assert!(!clean.contains('?'));
    assert!(!clean.bytes().any(|b| b == 0x00 || b == 0x07 || b == 0x1b));
}

#[test]
fn hover_card_fit_and_rect_bps_bounds_stay_valid_and_ascii() {
    assert!(RectBps::new(0, 0, BPS_SCALE, BPS_SCALE).is_valid_within_bounds());
    assert!(!RectBps::new(0, 0, 0, 100).is_valid_within_bounds());
    assert!(!RectBps::new(BPS_SCALE, 0, 1, 100).is_valid_within_bounds());

    let summary = build_hover_card_fit_summary(
        "A\u{202E}r\u{00AD}t\x1b",
        "{2}{W/U}",
        "Flying (This creature\u{200B} can only be blocked by flying.)\x07 ((unclosed",
        true,
    )
    .expect("hover summary");
    assert!(summary.all_pure_ascii);
    assert_eq!(summary.title_ascii, "Art");
    assert!(!summary.oracle_display_ascii.contains('\x07'));
    assert!(!summary.oracle_display_ascii.contains('\u{200B}'));
    assert!(summary.unbalanced_paren_count >= 1);
}
