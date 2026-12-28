//! G142.7 Section 6 regression QA for `ef-rich-card-text`:
//! colorblind badge parity, PUA unknown-token fallback and hydration gating,
//! and reminder/symbol wrapping boundary cases.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    FontDistributionProfile, MAX_REMINDER_BYTES, MAX_WRAP_LINES_CAP, PUA_UNKNOWN_FALLBACK,
    SymbolKind, SymbolRenderMode, audit_mana_font_coverage, build_colorblind_parity_table,
    fold_reminder_text_bounded, is_mana_font_allowed, is_pua_char, is_pure_ascii, mana_font_glyph,
    render_rich_text_ascii, resolve_effective_symbol_mode, wrap_oracle_text_bounded,
};

#[test]
fn unknown_token_pua_fallback_and_hydration_matrix() {
    let unknown_glyph = mana_font_glyph(&SymbolKind::Unknown("MYSTERY".to_owned()));
    assert_eq!(unknown_glyph.pua_char, PUA_UNKNOWN_FALLBACK);
    assert!(is_pua_char(PUA_UNKNOWN_FALLBACK));
    assert!(unknown_glyph.all_codepoints_in_pua());

    let cases = [
        (
            SymbolRenderMode::InlineSvg,
            FontDistributionProfile::Commercial,
            SymbolRenderMode::InlineSvg,
            false,
        ),
        (
            SymbolRenderMode::InlineSvg,
            FontDistributionProfile::NonCommercial,
            SymbolRenderMode::InlineSvg,
            false,
        ),
        (
            SymbolRenderMode::ManaFontCss {
                font_hydrated: false,
            },
            FontDistributionProfile::NonCommercial,
            SymbolRenderMode::InlineSvg,
            false,
        ),
        (
            SymbolRenderMode::ManaFontCss {
                font_hydrated: true,
            },
            FontDistributionProfile::NonCommercial,
            SymbolRenderMode::ManaFontCss {
                font_hydrated: true,
            },
            true,
        ),
        (
            SymbolRenderMode::ManaFontPua {
                font_hydrated: false,
            },
            FontDistributionProfile::NonCommercial,
            SymbolRenderMode::InlineSvg,
            false,
        ),
        (
            SymbolRenderMode::ManaFontPua {
                font_hydrated: true,
            },
            FontDistributionProfile::NonCommercial,
            SymbolRenderMode::ManaFontPua {
                font_hydrated: true,
            },
            true,
        ),
        (
            SymbolRenderMode::ManaFontCss {
                font_hydrated: true,
            },
            FontDistributionProfile::Commercial,
            SymbolRenderMode::InlineSvg,
            false,
        ),
        (
            SymbolRenderMode::ManaFontPua {
                font_hydrated: true,
            },
            FontDistributionProfile::Commercial,
            SymbolRenderMode::InlineSvg,
            false,
        ),
    ];

    for (mode, profile, expected_mode, expected_allowed) in cases {
        assert_eq!(resolve_effective_symbol_mode(mode, profile), expected_mode);
        assert_eq!(
            is_mana_font_allowed(mode, profile),
            expected_allowed,
            "mismatch for mode={mode:?} profile={profile:?}"
        );
    }

    let report = audit_mana_font_coverage();
    assert!(report.all_covered);
    assert!(report.missing_tokens.is_empty());

    let ascii_unknown = render_rich_text_ascii("Pay {MYSTERY} and {Z}.", None);
    assert!(is_pure_ascii(&ascii_unknown));
}

#[test]
fn colorblind_parity_core_colors_keep_distinct_non_color_semantics() {
    let table_a = build_colorblind_parity_table(&ColorblindPalette::ALL);
    let table_b = build_colorblind_parity_table(&ColorblindPalette::ALL);
    assert_eq!(table_a, table_b);

    let core_tokens = ["{W}", "{U}", "{B}", "{R}", "{G}", "{C}"];
    for palette in ColorblindPalette::ALL {
        let mut badges = BTreeSet::new();
        let mut fallbacks = BTreeSet::new();
        let mut labels = BTreeSet::new();

        for token in core_tokens {
            let row = table_a
                .iter()
                .find(|r| r.palette == palette && r.token == token)
                .expect("core token row present");
            assert!(row.meets_wcag_aaa, "{palette:?} {token} below WCAG AAA");
            assert!(badges.insert(row.letter_badge.clone()));
            assert!(fallbacks.insert(row.ascii_fallback.clone()));
            assert!(labels.insert(row.accessible_label.clone()));
        }
        assert_eq!(badges.len(), core_tokens.len());
        assert_eq!(fallbacks.len(), core_tokens.len());
        assert_eq!(labels.len(), core_tokens.len());
    }
}

#[test]
fn wrap_and_reminder_folding_edge_boundaries_and_determinism() {
    // Exact MAX_REMINDER_BYTES fits without truncation; +1 byte truncates cleanly.
    let exact = format!("({})", "x".repeat(MAX_REMINDER_BYTES - 2));
    assert_eq!(exact.len(), MAX_REMINDER_BYTES);
    let exact_res = fold_reminder_text_bounded(&exact, MAX_REMINDER_BYTES, true);
    assert!(!exact_res.truncated);
    assert!(!exact_res.folded);
    assert_eq!(exact_res.emitted_bytes, MAX_REMINDER_BYTES);

    let over = format!("({})", "x".repeat(MAX_REMINDER_BYTES - 1));
    assert_eq!(over.len(), MAX_REMINDER_BYTES + 1);
    let over_res = fold_reminder_text_bounded(&over, MAX_REMINDER_BYTES, true);
    assert!(over_res.truncated);
    assert!(over_res.emitted_bytes <= MAX_REMINDER_BYTES);
    assert!(over_res.text.ends_with("..."));

    // Hidden reminders increment folded_reminders without emitting tokens; unclosed
    // braces/parens terminate cleanly without panics or infinite loops.
    let hidden = wrap_oracle_text_bounded(
        "Flying (this (cannot) be blocked except by flyers) {W}{U",
        80_000,
        MAX_WRAP_LINES_CAP,
        3_500,
        6_000,
        false,
    )
    .expect("wrap hidden reminder");
    assert_eq!(hidden.folded_reminders, 1);
    assert_eq!(hidden.truncated_reminders, 0);
    assert!(hidden.total_symbols >= 1);

    let repeat = wrap_oracle_text_bounded(
        "Flying (this (cannot) be blocked except by flyers) {W}{U",
        80_000,
        MAX_WRAP_LINES_CAP,
        3_500,
        6_000,
        false,
    )
    .expect("repeat wrap");
    assert_eq!(hidden, repeat);

    let unclosed_paren = wrap_oracle_text_bounded(
        "Trample (unclosed reminder text",
        80_000,
        MAX_WRAP_LINES_CAP,
        3_500,
        6_000,
        true,
    )
    .expect("unclosed paren wrap");
    assert_eq!(unclosed_paren.folded_reminders, 0);
    assert!(unclosed_paren.lines.len() <= usize::from(MAX_WRAP_LINES_CAP));
}
