#![forbid(unsafe_code)]

//! Regression tests for G140.509 `ef-rich-card-text` audit hardening:
//! CSS/URL injection blocking in `generate_local_mana_font_css`, loyalty sentinel
//! collision rejection, overflow-safe text layout measurement, and pure-ASCII
//! runtime fidelity for Unicode dashes/bullets/Saga/loyalty tokens.

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    RichTextSpan, TextBoxConstraints, fit_oracle_text_to_box, generate_local_mana_font_css,
    measure_span_width_milli_px, tokenize_oracle_text,
};

#[test]
fn local_mana_font_css_blocks_css_breakout_traversal_and_remote_urls() {
    let payloads = [
        "https://cdn.example.com/fonts",
        "//evil.example.com/fonts",
        "data:text/css;base64,abc",
        "../secret/fonts",
        "/fonts') } body { background:red; } /*",
        "/fonts; @import 'evil.css'",
        "/fonts\\evil",
        "/fonts\n@import url(evil)",
    ];
    for bad in payloads {
        let css = generate_local_mana_font_css(bad);
        assert!(
            css.contains("url('/fonts/mana.woff2')") && css.contains("url('/fonts/mana.ttf')"),
            "payload {bad:?} must normalize to /fonts"
        );
        assert!(!css.contains("@import"));
        assert!(!css.contains("evil"));
        assert!(!css.contains("background:red"));
    }

    let custom = generate_local_mana_font_css("/assets/local_fonts-v1.2");
    assert!(custom.contains("url('/assets/local_fonts-v1.2/mana.woff2')"));
}

#[test]
fn loyalty_prefix_rejects_sentinel_collisions_and_preserves_unicode_tokens() {
    let min_col = tokenize_oracle_text("[-32768]: Exile target.", ColorblindPalette::Normal);
    assert!(!matches!(
        min_col.first(),
        Some(RichTextSpan::LoyaltyBadge(_))
    ));

    let max_col = tokenize_oracle_text("[+32767]: Draw two.", ColorblindPalette::Normal);
    assert!(!matches!(
        max_col.first(),
        Some(RichTextSpan::LoyaltyBadge(_))
    ));

    let minus_x = tokenize_oracle_text("[-X]: Scry X.", ColorblindPalette::Normal);
    assert!(matches!(
        minus_x.first(),
        Some(RichTextSpan::LoyaltyBadge(i16::MIN))
    ));

    let unicode_minus =
        tokenize_oracle_text("[\u{2212}3]: Exile target.", ColorblindPalette::Normal);
    assert!(matches!(
        unicode_minus.first(),
        Some(RichTextSpan::LoyaltyBadge(-3))
    ));

    let saga = tokenize_oracle_text("I, II \u{2014} Add {G}.", ColorblindPalette::Normal);
    assert!(matches!(
        saga.first(),
        Some(RichTextSpan::SagaChapterBadge(chs)) if chs == &[1, 2]
    ));

    let modal = tokenize_oracle_text("\u{2022} Draw a card.", ColorblindPalette::Normal);
    assert!(matches!(modal.first(), Some(RichTextSpan::ModalBullet)));
}

#[test]
fn layout_measurement_saturates_at_extreme_font_sizes_without_overflow() {
    let wide = measure_span_width_milli_px(
        &RichTextSpan::Plain("MMMMM \u{2014} WWWWW".to_owned()),
        u32::MAX,
    );
    assert_eq!(wide, u32::MAX);

    let constraints = TextBoxConstraints {
        width_milli_px: u32::MAX,
        height_milli_px: u32::MAX,
        padding_x_milli_px: 0,
        padding_y_milli_px: 0,
        max_font_milli_pt: u32::MAX,
        min_font_milli_pt: u32::MAX,
        font_step_milli_pt: 500,
        line_height_bps: 12_600,
        paragraph_gap_bps: 4_000,
        flavor_divider_milli_px: 8_000,
    };
    let laid = fit_oracle_text_to_box(
        "Flying {W/U}",
        None,
        &constraints,
        ColorblindPalette::Normal,
    );
    assert_eq!(laid.lines.len(), 1);
}
