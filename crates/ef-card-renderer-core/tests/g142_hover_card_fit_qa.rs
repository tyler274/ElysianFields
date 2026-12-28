#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_card_renderer_core::{
    ManaColor, ManaPip, ORACLE_FONT_MAX_TENTHS_PT, ORACLE_FONT_MIN_TENTHS_PT,
    build_hover_card_fit_summary, fold_hover_reminders_ascii, hover_pip_badge_ascii, is_pure_ascii,
};

#[test]
fn ascii_hover_pip_badges_cover_all_variants_with_unique_shapes() {
    let variants = [
        ManaPip::Generic(3),
        ManaPip::Variable("X".to_string()),
        ManaPip::Colored(ManaColor::White),
        ManaPip::Colored(ManaColor::Blue),
        ManaPip::Colored(ManaColor::Black),
        ManaPip::Colored(ManaColor::Red),
        ManaPip::Colored(ManaColor::Green),
        ManaPip::Colored(ManaColor::Colorless),
        ManaPip::Hybrid(ManaColor::White, ManaColor::Blue),
        ManaPip::Phyrexian(ManaColor::Black),
        ManaPip::Snow,
        ManaPip::Raw("E".to_string()),
    ];

    let mut seen_shapes = BTreeSet::new();
    for pip in &variants {
        let badge = hover_pip_badge_ascii(pip);
        assert!(is_pure_ascii(&badge.raw_symbol));
        assert!(is_pure_ascii(&badge.ascii_badge));
        assert!(is_pure_ascii(&badge.shape_tag));
        assert!(
            seen_shapes.insert(badge.shape_tag.clone()),
            "duplicate shape_tag {}",
            badge.shape_tag
        );
    }
}

#[test]
fn ascii_reminder_folding_sanitizes_unicode_and_preserves_unclosed() {
    let input = "Flying \u{2014} ward {2} (\u{201c}Counter unless you pay {2}.\u{201d})";
    let folded = fold_hover_reminders_ascii(input, true);
    assert!(is_pure_ascii(&folded.display_text));
    assert_eq!(folded.display_text, "Flying -- ward {2}");
    assert_eq!(folded.folded_clauses.len(), 1);
    assert_eq!(folded.folded_clauses[0], "\"Counter unless you pay {2}.\"");
    assert_eq!(folded.unbalanced_paren_count, 0);

    let unclosed = fold_hover_reminders_ascii("Menace (Still visible\u{2026}", true);
    assert!(is_pure_ascii(&unclosed.display_text));
    assert_eq!(unclosed.unbalanced_paren_count, 1);
    assert!(unclosed.display_text.contains("Menace"));
    assert!(unclosed.display_text.contains("Still visible..."));
}

#[test]
fn hover_card_fit_summary_steps_down_long_text_and_respects_floor() {
    let short = build_hover_card_fit_summary(
        "Trailblazer\u{2019}s Signet",
        "{2}{W}{U}",
        "Flying (This creature can't be blocked except by creatures with flying or reach.)",
        true,
    )
    .expect("canonical frame boxes are valid");
    assert!(short.all_pure_ascii);
    assert_eq!(short.mana_cost_ascii, "[2][W][U]");
    assert_eq!(short.pip_badges.len(), 3);
    assert_eq!(short.oracle_display_ascii, "Flying");
    assert_eq!(short.folded_reminders_ascii.len(), 1);
    assert_eq!(
        short.layout_report.oracle_font_tenths_pt,
        ORACLE_FONT_MAX_TENTHS_PT
    );
    assert!(short.layout_report.fits_without_truncation);

    let long_clause = "Whenever a creature you control attacks, draw a card and lose 1 life. ";
    let huge_oracle = long_clause.repeat(20);
    let long = build_hover_card_fit_summary("Verbose Saga", "{3}{B}{B}", &huge_oracle, true)
        .expect("canonical frame boxes are valid");
    assert!(long.all_pure_ascii);
    assert!(long.layout_report.oracle_font_tenths_pt >= ORACLE_FONT_MIN_TENTHS_PT);
    assert!(long.layout_report.oracle_font_tenths_pt < short.layout_report.oracle_font_tenths_pt);
    assert_eq!(
        long.layout_report.oracle_font_tenths_pt,
        ORACLE_FONT_MIN_TENTHS_PT
    );
}

#[test]
fn hover_card_fit_summary_digest_is_deterministic_and_sensitive() {
    let oracle = "Vigilance (Attacking doesn't cause this creature to tap.)";
    let a = build_hover_card_fit_summary("Skywatch", "{1}{W}", oracle, true).unwrap();
    let b = build_hover_card_fit_summary("Skywatch", "{1}{W}", oracle, true).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.digest_u64, b.digest_u64);

    let unfolded = build_hover_card_fit_summary("Skywatch", "{1}{W}", oracle, false).unwrap();
    assert_ne!(a.oracle_display_ascii, unfolded.oracle_display_ascii);
    assert_ne!(a.digest_u64, unfolded.digest_u64);

    let other_cost = build_hover_card_fit_summary("Skywatch", "{2}{W}", oracle, true).unwrap();
    assert_ne!(a.digest_u64, other_cost.digest_u64);
}
