//! Integration tests for Mana Font glyph coverage audit, high-contrast colorblind
//! badge + ASCII parity table, and bounded nested inline keyword link spans.

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    MAX_KEYWORD_SPAN_DEPTH, ManaTokenCategory, audit_mana_font_coverage,
    build_colorblind_parity_table, extract_nested_keyword_spans, is_pure_ascii,
    validate_span_ranges_ordered,
};

#[test]
fn mana_font_coverage_audits_all_symbol_categories_with_ascii_parity() {
    let report = audit_mana_font_coverage();
    assert!(report.all_covered, "missing: {:?}", report.missing_tokens);
    assert_eq!(report.covered_count, report.total_audited);
    assert!(report.total_audited >= 40);
    assert_ne!(report.digest_fnv1a, 0);

    for entry in &report.entries {
        assert!(entry.is_valid_pua);
        assert!(is_pure_ascii(&entry.ascii_fallback));
        assert!(is_pure_ascii(&entry.accessible_label));
    }
    assert!(
        report
            .entries
            .iter()
            .any(|e| e.category == ManaTokenCategory::SagaChapter)
    );
    assert!(
        report
            .entries
            .iter()
            .any(|e| e.category == ManaTokenCategory::DfcFaceMarker)
    );
    assert!(
        report
            .entries
            .iter()
            .any(|e| e.category == ManaTokenCategory::HybridPhyrexian)
    );
}

#[test]
fn colorblind_parity_table_meets_wcag_aaa_and_ascii_safety() {
    let rows = build_colorblind_parity_table(&ColorblindPalette::ALL);
    assert_eq!(rows.len(), ColorblindPalette::ALL.len() * 14);
    for row in &rows {
        assert!(row.meets_wcag_aaa, "contrast failed for {:?}", row);
        assert!(is_pure_ascii(&row.ascii_fallback));
        assert!(is_pure_ascii(&row.accessible_label));
        assert!(!row.letter_badge.is_empty());
    }
}

#[test]
fn nested_keyword_spans_preserve_order_bounds_and_cycle_safety() {
    let text = "Flying, double strike, ward {2}, initiative";
    let set = extract_nested_keyword_spans(text, 10, 32);
    assert!(set.max_depth_used < MAX_KEYWORD_SPAN_DEPTH);
    assert!(!set.truncated);
    assert_ne!(set.digest_fnv1a, 0);

    let root_ranges: Vec<(usize, usize)> = set
        .spans
        .iter()
        .filter(|s| s.depth == 0)
        .map(|s| (s.byte_start, s.byte_end))
        .collect();
    assert_eq!(root_ranges.len(), 4);
    assert!(validate_span_ranges_ordered(text.len(), &root_ranges));

    // Verify nested popover expansions (Flying -> Reach, Double Strike -> First Strike, Ward -> Hexproof, Initiative -> Monarch).
    for expected in ["reach", "first_strike", "hexproof", "monarch"] {
        assert!(
            set.spans
                .iter()
                .any(|s| s.mechanic_id == expected && s.depth == 1),
            "missing nested mechanic {expected}"
        );
    }

    // Strict truncation cap works cleanly.
    let capped = extract_nested_keyword_spans(text, 3, 2);
    assert_eq!(capped.spans.len(), 2);
    assert!(capped.truncated);

    // Determinism check.
    let set_again = extract_nested_keyword_spans(text, 10, 32);
    assert_eq!(set.digest_fnv1a, set_again.digest_fnv1a);
}
