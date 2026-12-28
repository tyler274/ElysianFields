#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    FontDistributionProfile, SymbolRenderMode, TextBoxConstraints, build_colorblind_parity_table,
    escape_xml, fit_oracle_text_to_box, is_mana_font_allowed, render_rich_text_with_mode,
    resolve_effective_symbol_mode, tokenize_oracle_text,
};

#[test]
fn commercial_profile_always_fails_closed_to_inline_svg() {
    for mode in [
        SymbolRenderMode::InlineSvg,
        SymbolRenderMode::ManaFontCss {
            font_hydrated: true,
        },
        SymbolRenderMode::ManaFontCss {
            font_hydrated: false,
        },
        SymbolRenderMode::ManaFontPua {
            font_hydrated: true,
        },
        SymbolRenderMode::ManaFontPua {
            font_hydrated: false,
        },
    ] {
        assert_eq!(
            resolve_effective_symbol_mode(mode, FontDistributionProfile::Commercial),
            SymbolRenderMode::InlineSvg
        );
        assert!(!is_mana_font_allowed(
            mode,
            FontDistributionProfile::Commercial
        ));
    }

    let spans = tokenize_oracle_text("{T}: Add {W}{U}.", ColorblindPalette::Normal);
    let html = render_rich_text_with_mode(
        &spans,
        SymbolRenderMode::ManaFontCss {
            font_hydrated: true,
        },
        FontDistributionProfile::Commercial,
    );
    assert!(html.contains(r#"data-symbol-mode="inline-svg""#));
    assert!(html.contains("<svg "));
    assert!(!html.contains(r#"class="ms "#));
}

#[test]
fn colorblind_parity_table_meets_wcag_aaa_across_all_palettes() {
    let rows = build_colorblind_parity_table(&ColorblindPalette::ALL);
    assert!(!rows.is_empty());
    for row in rows {
        assert!(
            row.meets_wcag_aaa,
            "token {} under {:?} failed WCAG AAA ({})",
            row.token, row.palette, row.contrast_ratio_x100
        );
        assert!(row.ascii_fallback.is_ascii());
        assert!(!row.letter_badge.is_empty());
    }
}

#[test]
fn xml_escape_strips_controls_and_bidi_and_tiny_box_fit_is_deterministic() {
    let hostile =
        "Tap\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF}\x00\x07\x1b\x7f <W>&\"U\"'B'";
    assert_eq!(
        escape_xml(hostile),
        "Tap &lt;W&gt;&amp;&quot;U&quot;&#39;B&#39;"
    );

    let tiny = TextBoxConstraints {
        width_milli_px: 1_000,
        height_milli_px: 1_000,
        padding_x_milli_px: 2_000,
        padding_y_milli_px: 2_000,
        ..TextBoxConstraints::default()
    };
    let a = fit_oracle_text_to_box(
        "Flying. Draw a card.",
        None,
        &tiny,
        ColorblindPalette::Normal,
    );
    let b = fit_oracle_text_to_box(
        "Flying. Draw a card.",
        None,
        &tiny,
        ColorblindPalette::Normal,
    );
    assert_eq!(a.digest_hex, b.digest_hex);
    assert!(!a.fits);
    assert!(a.font_milli_pt >= tiny.min_font_milli_pt);
}
