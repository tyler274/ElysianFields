//! Integration QA tests for mana-pip tokenization, reminder-text stripping/folding,
//! bounded pure-integer wrapping, and safe pure-ASCII fallback rendering.

#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::{ColorblindPalette, ManaColor};
use ef_rich_card_text::{
    ASCII_FLAVOR_DIVIDER, ASCII_MODAL_BULLET, ASCII_SAGA_DASH, DEFAULT_MAX_FONT_MILLI_PT,
    DEFAULT_MIN_FONT_MILLI_PT, LOYALTY_MINUS_X, LOYALTY_PLUS_X, MAX_INLINE_SYMBOL_RUN,
    MAX_REMINDER_BYTES, MAX_WRAP_LINE_WIDTH_MILLI_PX, MAX_WRAP_LINES_CAP,
    MIN_WRAP_LINE_WIDTH_MILLI_PX, RichCardTypesetter, SymbolKind, TextBoxConstraints,
    WrapBoundsError, WrapToken, can_fit_token_on_line, fold_reminder_text_bounded,
    format_inline_symbol, format_loyalty_badge_ascii, format_modal_bullet_ascii,
    format_saga_chapters_ascii, format_symbol_ascii, is_pure_ascii, parse_inline_symbol,
    parse_inline_symbol_kind, render_laid_out_box_ascii, render_rich_text_ascii,
    replace_inline_symbols_ascii, sanitize_to_ascii, symbol_accessible_label,
    symbol_run_width_milli_px, wrap_oracle_text_bounded, wrap_tokens_bounded,
};

#[test]
fn mana_pip_tokenization_and_wcag_contrast_across_palettes() {
    let cases = [
        ("{W}", SymbolKind::Mana(ManaColor::White)),
        ("{U}", SymbolKind::Mana(ManaColor::Blue)),
        ("{B}", SymbolKind::Mana(ManaColor::Black)),
        ("{R}", SymbolKind::Mana(ManaColor::Red)),
        ("{G}", SymbolKind::Mana(ManaColor::Green)),
        ("{C}", SymbolKind::Mana(ManaColor::Colorless)),
        ("{0}", SymbolKind::Generic(0)),
        ("{20}", SymbolKind::Generic(20)),
        ("{X}", SymbolKind::Variable('X')),
        ("{Y}", SymbolKind::Variable('Y')),
        ("{Z}", SymbolKind::Variable('Z')),
        (
            "{W/U}",
            SymbolKind::Hybrid(ManaColor::White, ManaColor::Blue),
        ),
        ("{2/R}", SymbolKind::Twobrid(ManaColor::Red)),
        ("{B/P}", SymbolKind::Phyrexian(ManaColor::Black)),
        (
            "{G/W/P}",
            SymbolKind::HybridPhyrexian(ManaColor::Green, ManaColor::White),
        ),
        ("{T}", SymbolKind::Tap),
        ("{Q}", SymbolKind::Untap),
        ("{E}", SymbolKind::Energy),
        ("{S}", SymbolKind::Snow),
        ("{CHAOS}", SymbolKind::Chaos),
        ("{P}", SymbolKind::Planeswalk),
        ("{A}", SymbolKind::Acorn),
    ];

    for (token, expected_kind) in cases {
        let parsed = parse_inline_symbol_kind(token);
        assert_eq!(parsed, expected_kind, "mismatch for {token}");
        assert_eq!(format_inline_symbol(&parsed), token);
        assert!(!symbol_accessible_label(&parsed).is_empty());

        for palette in ColorblindPalette::ALL {
            let sym = parse_inline_symbol(token, palette);
            assert_eq!(sym.kind, expected_kind);
            assert_eq!(sym.braced(), token);
            assert!(
                sym.meets_wcag_aaa(),
                "token {token} under {palette:?} fell below WCAG AAA: {}",
                sym.contrast_ratio_x100
            );
            assert!(sym.width_milli_em() > 0);
        }
    }

    // Invalid / unrecognized sequences fall back to SymbolKind::Unknown without panicking.
    for unknown in ["{}", "{21}", "{01}", "{W/W}", "{FOOBAR}"] {
        assert!(
            matches!(parse_inline_symbol_kind(unknown), SymbolKind::Unknown(_)),
            "expected Unknown for {unknown}"
        );
    }

    // Hybrid and hybrid-Phyrexian carry distinct secondary pip metadata.
    let hybrid_phy = parse_inline_symbol("{G/W/P}", ColorblindPalette::Normal);
    assert!(hybrid_phy.secondary_glyph.is_some());
    assert!(hybrid_phy.secondary_foreground_hex.is_some());
}

#[test]
fn reminder_text_folding_stripping_and_utf8_truncation_bounds() {
    let short_reminder = "(This creature can't be blocked except by creatures with flying.)";

    let stripped = fold_reminder_text_bounded(short_reminder, MAX_REMINDER_BYTES, false);
    assert!(stripped.folded);
    assert!(!stripped.truncated);
    assert!(stripped.text.is_empty());
    assert_eq!(stripped.emitted_bytes, 0);
    assert_eq!(stripped.original_bytes, short_reminder.len());

    let kept = fold_reminder_text_bounded(short_reminder, MAX_REMINDER_BYTES, true);
    assert!(!kept.folded);
    assert!(!kept.truncated);
    assert_eq!(kept.text, short_reminder);
    assert_eq!(kept.emitted_bytes, short_reminder.len());

    // Multi-byte UTF-8 reminder exceeding MAX_REMINDER_BYTES truncates cleanly on char boundary.
    let long_utf8 = format!("({})", "\u{2014}note ".repeat(60));
    assert!(long_utf8.len() > MAX_REMINDER_BYTES);
    let trunc = fold_reminder_text_bounded(&long_utf8, MAX_REMINDER_BYTES + 100, true);
    assert!(!trunc.folded);
    assert!(trunc.truncated);
    assert!(trunc.emitted_bytes <= MAX_REMINDER_BYTES);
    assert!(trunc.text.ends_with("..."));
    assert_eq!(trunc.emitted_bytes, trunc.text.len());

    // Tiny cap below ellipsis width folds and marks truncated without panicking.
    let tiny = fold_reminder_text_bounded("(abc)", 2, true);
    assert!(tiny.folded);
    assert!(tiny.truncated);
    assert!(tiny.text.is_empty());

    // wrap_oracle_text_bounded records folded vs truncated reminder counts.
    let oracle_with_reminder = format!("Flying {short_reminder} Add {{G}}{{U}}.");
    let folded_wrap =
        wrap_oracle_text_bounded(&oracle_with_reminder, 180_000, 8, 5_000, 8_000, false)
            .expect("folded wrap");
    assert_eq!(folded_wrap.folded_reminders, 1);
    assert_eq!(folded_wrap.truncated_reminders, 0);
    assert_eq!(folded_wrap.total_symbols, 2);

    let oracle_long_rem = format!("Haste {long_utf8}");
    let trunc_wrap = wrap_oracle_text_bounded(&oracle_long_rem, 180_000, 8, 5_000, 8_000, true)
        .expect("truncated wrap");
    assert_eq!(trunc_wrap.folded_reminders, 0);
    assert_eq!(trunc_wrap.truncated_reminders, 1);
    assert!(trunc_wrap.lines.len() <= 8);
}

#[test]
fn bounded_wrapping_line_limits_and_dynamic_box_fit_determinism() {
    assert_eq!(symbol_run_width_milli_px(0, 8_000, 1_000), 0);
    assert_eq!(symbol_run_width_milli_px(1, 8_000, 1_000), 8_000);
    assert_eq!(symbol_run_width_milli_px(4, 8_000, 1_000), 35_000);

    // Overflow-safe line fit check near u32::MAX.
    assert!(!can_fit_token_on_line(u32::MAX, 1, 1, u32::MAX));
    assert!(can_fit_token_on_line(0, u32::MAX, 1_000, u32::MAX));

    // Invalid bounds fail closed.
    assert_eq!(
        wrap_tokens_bounded(&[], MIN_WRAP_LINE_WIDTH_MILLI_PX - 1, 4, 2_000),
        Err(WrapBoundsError::InvalidLineWidth {
            width_milli_px: MIN_WRAP_LINE_WIDTH_MILLI_PX - 1
        })
    );
    assert_eq!(
        wrap_tokens_bounded(&[], MAX_WRAP_LINE_WIDTH_MILLI_PX + 1, 4, 2_000),
        Err(WrapBoundsError::InvalidLineWidth {
            width_milli_px: MAX_WRAP_LINE_WIDTH_MILLI_PX + 1
        })
    );
    assert_eq!(
        wrap_tokens_bounded(&[], 50_000, 0, 2_000),
        Err(WrapBoundsError::InvalidMaxLines { max_lines: 0 })
    );
    assert_eq!(
        wrap_tokens_bounded(&[], 50_000, MAX_WRAP_LINES_CAP + 1, 2_000),
        Err(WrapBoundsError::InvalidMaxLines {
            max_lines: MAX_WRAP_LINES_CAP + 1
        })
    );

    // Truncation and single-token overflow flags.
    let tokens = vec![
        WrapToken::Word {
            text: "WideToken".to_owned(),
            width_milli_px: 20_000,
        },
        WrapToken::ManaSymbolRun {
            symbol_count: MAX_INLINE_SYMBOL_RUN,
            pip_width_milli_px: 2_000,
            gap_milli_px: 250,
        },
        WrapToken::Word {
            text: "OverflowTail".to_owned(),
            width_milli_px: 8_000,
        },
    ];
    let wrapped = wrap_tokens_bounded(&tokens, 10_000, 2, 1_000).expect("bounded wrap");
    assert_eq!(wrapped.lines.len(), 2);
    assert!(wrapped.truncated_lines);
    assert!(wrapped.single_token_overflow);
    assert!(wrapped.max_line_width_used_milli_px <= 10_000);

    // Consecutive inline symbol run splits at MAX_INLINE_SYMBOL_RUN.
    let twenty_pips = "{W}".repeat(20);
    let pip_wrap =
        wrap_oracle_text_bounded(&twenty_pips, 200_000, 8, 5_000, 8_000, true).expect("pip wrap");
    assert_eq!(pip_wrap.total_symbols, 20);
    assert!(pip_wrap.lines.len() <= 8);

    // Dynamic box-fit shrinks deterministically and matches digest across repeat calls.
    let typesetter = RichCardTypesetter::default();
    let short = typesetter.fit("Draw a card.", None);
    assert!(short.fits);
    assert_eq!(short.font_milli_pt, DEFAULT_MAX_FONT_MILLI_PT);

    let verbose = "Vigilance, deathtouch, haste\n\n\
        Whenever this creature deals combat damage to a player, pay {G/W/P}{2/R}{T} to draw a card and gain {E}{E}. \
        (Each energy counter stays on you until spent.)\n\n\
        Landfall \u{2014} Whenever a land enters under your control, add {W}, {U}, {B}, {R}, or {G}. \
        Activate only once each turn as a sorcery.";
    let r1 = typesetter.fit(verbose, Some("Old brass rings quiet in the rain."));
    let r2 = typesetter.fit(verbose, Some("Old brass rings quiet in the rain."));
    assert_eq!(r1, r2);
    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert!(r1.font_milli_pt >= DEFAULT_MIN_FONT_MILLI_PT);
    assert!(r1.font_milli_pt <= DEFAULT_MAX_FONT_MILLI_PT);
    assert!(r1.fits);
    assert!(
        r1.content_width_milli_px
            <= TextBoxConstraints::standard_card_oracle_box().inner_width_milli_px()
    );
}

#[test]
fn safe_ascii_fallback_and_layout_rendering_emit_pure_ascii() {
    let unicode_sample = "I, II \u{2014} \u{2022} Pay {W/U}{2/R}{B/P}{T}: \u{00A7} 3.1 \u{201C}storm\u{201D} \u{2018}ok\u{2019} \u{2013} \u{2212}1 \u{2026} \u{E600}";
    let sanitized = sanitize_to_ascii(unicode_sample);
    assert!(is_pure_ascii(&sanitized), "non-ascii leaked: {sanitized}");
    assert!(sanitized.contains("--"));
    assert!(sanitized.contains('*'));
    assert!(sanitized.contains("Sec. 3.1"));
    assert!(sanitized.contains("..."));
    assert!(sanitized.contains('?'));

    let replaced = replace_inline_symbols_ascii("Tap {T}, add {G/W/P}{2/U}{CHAOS}{99}.");
    assert!(is_pure_ascii(&replaced));
    assert!(replaced.contains("[T]"));
    assert!(replaced.contains("[G/W/P]"));
    assert!(replaced.contains("[2/U]"));
    assert!(replaced.contains("[CHAOS]"));
    assert!(replaced.contains("[99]"));

    assert_eq!(format_symbol_ascii(&SymbolKind::Tap), "[T]");
    assert_eq!(
        format_symbol_ascii(&SymbolKind::Unknown(" \u{2014}X ".to_owned())),
        "[--X]"
    );
    assert_eq!(format_loyalty_badge_ascii(LOYALTY_PLUS_X), "[+X]");
    assert_eq!(format_loyalty_badge_ascii(LOYALTY_MINUS_X), "[-X]");
    assert_eq!(format_loyalty_badge_ascii(2), "[+2]");
    assert_eq!(format_loyalty_badge_ascii(0), "[0]");
    assert_eq!(format_loyalty_badge_ascii(-3), "[-3]");
    assert_eq!(
        format_saga_chapters_ascii(&[1, 2, 3]),
        format!("I, II, III{ASCII_SAGA_DASH}")
    );
    assert_eq!(format_modal_bullet_ascii(), ASCII_MODAL_BULLET);

    let oracle =
        "I, II \u{2014} Choose one \u{2014}\n\u{2022} Add {W}{U}{T}.\n\u{2022} Pay {G/P}: Scry 1.";
    let flavor = "\u{201C}Keep it plain.\u{201D} \u{2014} Archivist";
    let rendered = render_rich_text_ascii(oracle, Some(flavor));
    assert!(is_pure_ascii(&rendered), "rendered non-ascii: {rendered}");
    assert!(rendered.contains(ASCII_FLAVOR_DIVIDER));
    assert!(rendered.contains(ASCII_MODAL_BULLET));
    assert!(rendered.contains("[W][U][T]"));
    assert!(rendered.contains("[G/P]"));

    let typesetter = RichCardTypesetter::default();
    let laid_out = typesetter.fit(oracle, Some(flavor));
    let boxed_ascii = render_laid_out_box_ascii(&laid_out);
    assert!(
        is_pure_ascii(&boxed_ascii),
        "laid-out ASCII leaked non-ascii: {boxed_ascii}"
    );
    assert!(boxed_ascii.contains(ASCII_FLAVOR_DIVIDER));
}
