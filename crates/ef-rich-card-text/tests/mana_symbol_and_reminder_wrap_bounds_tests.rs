#![forbid(unsafe_code)]
//! Integration tests for bounded oracle line wrapping, inline mana-symbol run
//! width accounting, and UTF-8-safe reminder-text folding/truncation caps.

use ef_rich_card_text::{
    MAX_INLINE_SYMBOL_RUN, MAX_WRAP_LINES_CAP, RICH_TEXT_WRAP_KANI_HARNESS_COUNT, WrapBoundsError,
    WrapToken, can_fit_token_on_line, fold_reminder_text_bounded, symbol_run_width_milli_px,
    wrap_oracle_text_bounded, wrap_tokens_bounded,
};

#[test]
fn symbol_run_width_and_line_fit_are_exact() {
    assert_eq!(RICH_TEXT_WRAP_KANI_HARNESS_COUNT, 2);
    assert_eq!(symbol_run_width_milli_px(0, 10_000, 1_250), 0);
    assert_eq!(symbol_run_width_milli_px(1, 10_000, 1_250), 10_000);
    assert_eq!(symbol_run_width_milli_px(3, 10_000, 1_250), 32_500);
    assert!(can_fit_token_on_line(0, 50_000, 4_000, 50_000));
    assert!(can_fit_token_on_line(20_000, 26_000, 4_000, 50_000));
    assert!(!can_fit_token_on_line(20_000, 26_001, 4_000, 50_000));
}

#[test]
fn reminder_folding_hides_or_truncates_safely_on_utf8_boundaries() {
    let sample = "(If a creature would die, exile it instead \u{2014} long note)";
    let hidden = fold_reminder_text_bounded(sample, 40, false);
    assert!(hidden.folded);
    assert_eq!(hidden.emitted_bytes, 0);
    assert!(!hidden.truncated);

    let truncated = fold_reminder_text_bounded(sample, 24, true);
    assert!(!truncated.folded);
    assert!(truncated.truncated);
    assert!(truncated.emitted_bytes <= 24);
    assert!(truncated.text.ends_with("..."));

    let tiny = fold_reminder_text_bounded(sample, 2, true);
    assert!(tiny.truncated);
    assert_eq!(tiny.emitted_bytes, 0);
}

#[test]
fn oracle_wrapper_handles_symbol_runs_reminders_and_caps_lines() {
    let text = "Pay {W}{U}{B}{R}{G}: Draw three cards. (Reminder text stays folded cleanly.)";
    let folded = wrap_oracle_text_bounded(text, 120_000, 6, 6_000, 10_000, false).expect("wrap ok");
    assert_eq!(folded.total_symbols, 5);
    assert_eq!(folded.folded_reminders, 1);
    assert!(folded.lines.len() <= 6);
    assert!(folded.max_line_width_used_milli_px <= 120_000);
    assert!(!folded.truncated_lines);

    let shown = wrap_oracle_text_bounded(text, 120_000, 6, 6_000, 10_000, true).expect("wrap ok");
    assert_eq!(shown.folded_reminders, 0);
    assert!(shown.lines.len() >= folded.lines.len());

    // Line cap stops cleanly and sets truncated_lines.
    let capped = wrap_oracle_text_bounded(text, 60_000, 2, 6_000, 10_000, true).expect("capped");
    assert_eq!(capped.lines.len(), 2);
    assert!(capped.truncated_lines);

    // Reject invalid parameters cleanly.
    assert_eq!(
        wrap_tokens_bounded(&[], 500, 4, 2_000),
        Err(WrapBoundsError::InvalidLineWidth {
            width_milli_px: 500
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

    // Long mana run splits cleanly at MAX_INLINE_SYMBOL_RUN.
    let long_run = "{W}".repeat(usize::from(MAX_INLINE_SYMBOL_RUN) + 2);
    let run_res =
        wrap_oracle_text_bounded(&long_run, 200_000, 4, 6_000, 10_000, false).expect("long run");
    assert_eq!(run_res.total_symbols, u32::from(MAX_INLINE_SYMBOL_RUN) + 2);
    let single = WrapToken::ManaSymbolRun {
        symbol_count: 1,
        pip_width_milli_px: 10_000,
        gap_milli_px: 1_250,
    };
    assert_eq!(single.width_milli_px(), 10_000);
}
