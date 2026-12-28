//! G144.18 QA suite for `ef-rich-card-text`.
//!
//! Verifies `sanitize_to_ascii` strips bidi overrides (RLO/LRO/isolates), soft
//! hyphens, word joiners, and raw ASCII control characters (preserving `\n`, `\r`,
//! `\t`), and verifies box-fit integer layout determinism across zero/tiny bounds.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    TextBoxConstraints, fit_oracle_text_to_box, render_rich_text_ascii, sanitize_to_ascii,
};

#[test]
fn rich_text_ascii_strips_bidi_invisible_and_control_chars() {
    let hostile = "Draw\u{00AD}\u{061C}\u{180E}\u{200B}\u{200F}\u{202A}\u{202E}\u{2060}\u{2069}\u{FEFF} two\x00\x07\x1b\r\n\tcards";
    let clean = sanitize_to_ascii(hostile);
    assert_eq!(clean, "Draw two\r\n\tcards");
    assert!(clean.is_ascii());
    assert!(!clean.contains('?'));

    let rendered = render_rich_text_ascii(
        "{T}: Add {W}\u{202E}\x1b.",
        Some("Flavor\u{00AD}\u{2060} text"),
    );
    assert!(rendered.is_ascii());
    assert!(!rendered.contains('?'));
    assert!(!rendered.contains('\x1b'));
    assert!(rendered.contains("[T]"));
    assert!(rendered.contains("[W]"));
}

#[test]
fn rich_text_layout_handles_zero_and_tiny_boxes_deterministically() {
    let zero_box = TextBoxConstraints {
        width_milli_px: 0,
        height_milli_px: 0,
        padding_x_milli_px: 10_000,
        padding_y_milli_px: 10_000,
        max_font_milli_pt: 0,
        min_font_milli_pt: 0,
        font_step_milli_pt: 0,
        ..TextBoxConstraints::default()
    };
    let a = fit_oracle_text_to_box(
        "Flying. Draw a card.",
        None,
        &zero_box,
        ColorblindPalette::Normal,
    );
    let b = fit_oracle_text_to_box(
        "Flying. Draw a card.",
        None,
        &zero_box,
        ColorblindPalette::Normal,
    );
    assert_eq!(a.digest_hex, b.digest_hex);
    assert!(!a.fits);
    assert!(a.font_milli_pt >= 1);
    assert_eq!(a.digest_hex.len(), 16);
}
