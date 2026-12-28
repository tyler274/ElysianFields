#![forbid(unsafe_code)]

use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_rich_card_text::{
    MAX_REMINDER_BYTES, MAX_WRAP_LINES_CAP, WrapBoundsError, WrapToken, fold_reminder_text_bounded,
    is_pure_ascii, parse_inline_symbol, render_rich_text_ascii, sanitize_to_ascii,
    symbol_run_width_milli_px, wrap_tokens_bounded,
};

#[test]
fn rich_card_text_ascii_fallback_and_symbol_parsing_stay_pure_ascii() {
    let oracle =
        "Landfall \u{2014} Pay {W}{U/B}{2/G}{R/P} and {T}: Gain {E}{S}. \u{201c}Reminder\u{201d}";
    let ascii = render_rich_text_ascii(oracle, Some("Flavor \u{2014} \u{2018}quote\u{2019}."));
    assert!(is_pure_ascii(&ascii));
    assert!(is_pure_ascii(&sanitize_to_ascii(
        "\u{e600}\u{2014}\u{00e9}"
    )));

    for token in [
        "{W}", "{U/B}", "{2/G}", "{R/P}", "{T}", "{E}", "{S}", "{XYZ}",
    ] {
        let sym = parse_inline_symbol(token, ColorblindPalette::Normal);
        assert!(sym.accessible_label.is_ascii());
    }
}

#[test]
fn bounded_wrap_and_reminder_folding_enforce_caps_and_utf8_boundaries() {
    assert_eq!(symbol_run_width_milli_px(0, 1_000, 200), 0);
    assert_eq!(symbol_run_width_milli_px(3, 1_000, 200), 3_400);

    let hidden = fold_reminder_text_bounded("secret reminder", 64, false);
    assert!(hidden.folded && hidden.emitted_bytes == 0 && hidden.text.is_empty());

    let multi = "\u{00e9}".repeat(200);
    let capped = fold_reminder_text_bounded(&multi, usize::MAX, true);
    assert!(capped.truncated);
    assert!(capped.emitted_bytes <= MAX_REMINDER_BYTES);
    assert!(capped.text.ends_with("..."));

    let tiny = fold_reminder_text_bounded("abcdef", 2, true);
    assert!(tiny.folded && tiny.truncated && tiny.text.is_empty());

    let tokens = [WrapToken::Word {
        text: "hello".to_owned(),
        width_milli_px: 2_000,
    }];
    assert_eq!(
        wrap_tokens_bounded(&tokens, 0, 4, 200),
        Err(WrapBoundsError::InvalidLineWidth { width_milli_px: 0 })
    );
    assert_eq!(
        wrap_tokens_bounded(&tokens, 10_000, 0, 200),
        Err(WrapBoundsError::InvalidMaxLines { max_lines: 0 })
    );
    assert_eq!(
        wrap_tokens_bounded(&tokens, 10_000, MAX_WRAP_LINES_CAP + 1, 200),
        Err(WrapBoundsError::InvalidMaxLines {
            max_lines: MAX_WRAP_LINES_CAP + 1,
        })
    );
    let wrapped = wrap_tokens_bounded(&tokens, 10_000, 4, 200).expect("valid wrap");
    assert_eq!(wrapped.lines.len(), 1);
    assert!(!wrapped.truncated_lines);
}
