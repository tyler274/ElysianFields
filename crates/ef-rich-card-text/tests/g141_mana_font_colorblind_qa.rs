#![forbid(unsafe_code)]
//! Wave G141.14 Desktop Visual QA Pass #21 suite for `ef-rich-card-text`.
//!
//! Covers:
//! - Mana-font PUA/CSS/SVG/ASCII fallback coverage and Commercial InlineSvg gating
//! - Colorblind parity table across all `ColorblindPalette` variants
//! - CSS URL injection and HTML/SVG XSS escaping
//! - Bounded mana-symbol wrapping (`MAX_INLINE_SYMBOL_RUN`, `MAX_WRAP_LINES_CAP`)
//! - UTF-8-safe reminder folding/truncation across multi-byte scripts
//! - Nested keyword popover depth/span bounds and cycle safety
//! - Pure-ASCII zero-tofu fallback rendering

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    FontDistributionProfile, MAX_INLINE_SYMBOL_RUN, MAX_KEYWORD_SPAN_DEPTH, MAX_KEYWORD_SPANS,
    MAX_REMINDER_BYTES, MAX_WRAP_LINES_CAP, MIN_WRAP_LINE_WIDTH_MILLI_PX, PUA_WHITE,
    SymbolRenderMode, WrapBoundsError, audit_mana_font_coverage, build_colorblind_parity_table,
    clamp_span_depth_cap, escape_xml, extract_nested_keyword_spans, fold_reminder_text_bounded,
    generate_local_mana_font_css, is_pure_ascii, render_rich_text_ascii,
    render_rich_text_with_mode_and_palette, resolve_effective_symbol_mode, sanitize_to_ascii,
    tokenize_oracle_text, validate_span_ranges_ordered, wrap_oracle_text_bounded,
};

#[test]
fn mana_font_coverage_and_colorblind_parity_table_hold() {
    let cov_a = audit_mana_font_coverage();
    let cov_b = audit_mana_font_coverage();
    assert_eq!(cov_a, cov_b);
    assert!(cov_a.all_covered);
    assert_eq!(cov_a.covered_count, cov_a.total_audited);
    assert!(cov_a.missing_tokens.is_empty());
    assert_ne!(cov_a.digest_fnv1a, 0);

    for entry in &cov_a.entries {
        assert!(entry.is_valid_pua);
        assert!(!entry.css_classes.is_empty());
        assert!(is_pure_ascii(&entry.ascii_fallback));
        assert!(!entry.ascii_fallback.is_empty());
        assert!(!entry.accessible_label.is_empty());
    }

    let rows = build_colorblind_parity_table(&ColorblindPalette::ALL);
    assert_eq!(rows.len(), ColorblindPalette::ALL.len() * 14);
    for row in &rows {
        assert!(is_pure_ascii(&row.ascii_fallback));
        assert!(is_pure_ascii(&row.letter_badge));
        assert!(!row.accessible_label.is_empty());
        assert!(row.foreground_hex.starts_with('#'));
        assert!(row.background_hex.starts_with('#'));
        assert!(row.meets_wcag_aaa);
    }
}

#[test]
fn commercial_mode_forces_svg_and_blocks_css_url_and_xss_payloads() {
    let requested_css = SymbolRenderMode::ManaFontCss {
        font_hydrated: true,
    };
    let requested_pua = SymbolRenderMode::ManaFontPua {
        font_hydrated: true,
    };
    assert_eq!(
        resolve_effective_symbol_mode(requested_css, FontDistributionProfile::Commercial),
        SymbolRenderMode::InlineSvg
    );
    assert_eq!(
        resolve_effective_symbol_mode(requested_pua, FontDistributionProfile::Commercial),
        SymbolRenderMode::InlineSvg
    );

    let hostile_urls = [
        "javascript:alert(1)",
        "https://evil.example/mana",
        "//evil.example/mana",
        "data:text/css;base64,QQ==",
        "../secret/fonts",
        "/fonts') } body{display:none} /*",
        "/fonts\r\n@import 'evil.css'",
    ];
    for url in hostile_urls {
        let css = generate_local_mana_font_css(url);
        assert!(css.contains("url('/fonts/mana.woff2')"));
        assert!(!css.contains("evil"));
        assert!(!css.contains("javascript:"));
        assert!(!css.contains("@import"));
    }

    let xss = "<script>alert('xss')</script> {W/U} (\"onload='evil'\")";
    let spans = tokenize_oracle_text(xss, ColorblindPalette::Deuteranopia);
    let html = render_rich_text_with_mode_and_palette(
        &spans,
        None,
        requested_pua,
        FontDistributionProfile::Commercial,
        ColorblindPalette::Deuteranopia,
    );
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;"));
    assert!(html.contains(r#"class="ef-mana-pip""#));
    assert_eq!(escape_xml("<>&\"'"), "&lt;&gt;&amp;&quot;&#39;");
}

#[test]
fn bounded_mana_symbol_wrapping_and_utf8_reminder_folding() {
    // Oversized run of 60 consecutive mana symbols splits cleanly within bounds.
    let huge_run = "{W}".repeat(60);
    let wrapped =
        wrap_oracle_text_bounded(&huge_run, 25_000, MAX_WRAP_LINES_CAP, 3_500, 6_000, true)
            .expect("wrap huge run");
    assert_eq!(wrapped.total_symbols, 60);
    assert!(wrapped.lines.len() <= usize::from(MAX_WRAP_LINES_CAP));
    const {
        assert!(MAX_INLINE_SYMBOL_RUN == 16);
    }

    // Invalid width / max_lines fail closed.
    assert!(matches!(
        wrap_oracle_text_bounded(
            "Flying",
            MIN_WRAP_LINE_WIDTH_MILLI_PX - 1,
            4,
            3_500,
            6_000,
            true
        ),
        Err(WrapBoundsError::InvalidLineWidth { .. })
    ));
    assert!(matches!(
        wrap_oracle_text_bounded("Flying", 25_000, 0, 3_500, 6_000, true),
        Err(WrapBoundsError::InvalidMaxLines { max_lines: 0 })
    ));
    assert!(matches!(
        wrap_oracle_text_bounded("Flying", 25_000, MAX_WRAP_LINES_CAP + 1, 3_500, 6_000, true),
        Err(WrapBoundsError::InvalidMaxLines { .. })
    ));

    // Multi-byte UTF-8 reminder text truncates strictly on char boundaries.
    let multibyte = format!(
        "({}{}{})",
        "\u{2014} ",
        "\u{65E5}\u{672C}\u{8A9E}".repeat(40),
        " \u{1F525}"
    );
    let folded = fold_reminder_text_bounded(&multibyte, MAX_REMINDER_BYTES, true);
    assert!(folded.truncated);
    assert!(!folded.folded);
    assert!(folded.emitted_bytes <= MAX_REMINDER_BYTES);
    assert!(folded.text.ends_with("..."));

    let tiny = fold_reminder_text_bounded("(abcd)", 2, true);
    assert!(tiny.folded);
    assert!(tiny.truncated);
    assert_eq!(tiny.emitted_bytes, 0);

    let hidden = fold_reminder_text_bounded("(Reminder text)", MAX_REMINDER_BYTES, false);
    assert!(hidden.folded);
    assert!(!hidden.truncated);
    assert!(hidden.text.is_empty());
}

#[test]
fn nested_keyword_spans_bound_depth_cycles_and_ordering() {
    assert_eq!(clamp_span_depth_cap(u8::MAX), MAX_KEYWORD_SPAN_DEPTH);

    let text = "Flying, reach, double strike, trample, deathtouch, ward {2}, hexproof, \
                lifelink, vigilance, haste, menace, indestructible, initiative, monarch, partner.";
    let set = extract_nested_keyword_spans(text, u8::MAX, usize::MAX);
    assert!(!set.spans.is_empty());
    assert!(set.spans.len() <= MAX_KEYWORD_SPANS);
    assert!(set.max_depth_used < MAX_KEYWORD_SPAN_DEPTH);
    assert_ne!(set.digest_fnv1a, 0);

    // Depth-0 inline spans must be strictly ordered and in bounds.
    let root_ranges: Vec<(usize, usize)> = set
        .spans
        .iter()
        .filter(|s| s.depth == 0)
        .map(|s| (s.byte_start, s.byte_end))
        .collect();
    assert!(validate_span_ranges_ordered(text.len(), &root_ranges));
    for &(start, end) in &root_ranges {
        assert!(text.is_char_boundary(start) && text.is_char_boundary(end));
    }

    // Zero depth/span caps emit empty sets cleanly.
    assert!(extract_nested_keyword_spans(text, 0, 10).spans.is_empty());
    assert!(extract_nested_keyword_spans(text, 2, 0).spans.is_empty());
}

#[test]
fn pure_ascii_zero_tofu_fallback_strips_non_ascii_and_pua() {
    let oracle = format!(
        "I, II \u{2014} Pay {{G/W/P}} or {{2/R}} and {{T}}{} \
         \u{2022} Caf\u{00E9} \u{201C}quoted\u{201D} \u{00A7}613.1 \u{2264} 5 \u{200B}{PUA_WHITE}\n\
         [-3]: Deal 2 damage.",
        ""
    );
    let flavor = Some("L\u{00FA}thien\u{2019}s vow \u{2014} \u{2026}");
    let ascii = render_rich_text_ascii(&oracle, flavor);
    assert!(is_pure_ascii(&ascii));
    assert!(ascii.contains("[G/W/P]"));
    assert!(ascii.contains("[2/R]"));
    assert!(ascii.contains("[T]"));
    assert!(ascii.contains("I, II --"));
    assert!(ascii.contains("[-3]"));
    assert!(ascii.contains("Cafe"));
    assert!(ascii.contains("Sec. 613.1"));
    assert!(ascii.contains("<="));
    assert!(ascii.contains("?")); // PUA glyph replaced deterministically

    let raw_sanitized = sanitize_to_ascii("\u{2192} \u{00B1}1\u{00B0} \u{00D7}2 \u{FEFF}");
    assert_eq!(raw_sanitized, "-> +/-1 deg x2 ");
    assert!(is_pure_ascii(&raw_sanitized));
}
