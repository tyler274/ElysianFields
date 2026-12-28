#![forbid(unsafe_code)]
//! G144.92 QA suite for `m1-text-i18n`.
//!
//! Covers locale parsing fallback/rejection, wrap-width and bidi-run ceiling
//! clamping, and UTF-8 scalar-safe truncation on multibyte and Indic strings.

use m1_text_i18n::{
    Locale, MAX_BIDI_RUNS, MAX_WRAP_WIDTH, MIN_BIDI_RUNS, MIN_WRAP_WIDTH, TextDirection,
    TextI18nBoundsError, admit_bidi_runs_bounded_pure, clamp_bidi_run_cap_pure,
    clamp_wrap_width_pure, truncate_utf8_safe, validate_bidi_run_cap, validate_wrap_width,
};

#[test]
fn locale_parsing_handles_aliases_and_rejects_unknown_tags() {
    assert_eq!(Locale::parse_bcp47("en_US"), Ok(Locale::En));
    assert_eq!(Locale::parse_bcp47("zh-Hans"), Ok(Locale::ZhHans));
    assert_eq!(
        Locale::parse_bcp47("ar-SA").unwrap().direction(),
        TextDirection::Rtl
    );
    assert_eq!(
        Locale::parse_bcp47("he-IL").unwrap().direction(),
        TextDirection::Rtl
    );
    assert!(Locale::parse_bcp47("").is_err());
    assert!(Locale::parse_bcp47("../etc/passwd").is_err());
}

#[test]
fn wrap_width_bidi_caps_and_utf8_truncation_stay_safe() {
    assert_eq!(clamp_wrap_width_pure(0), MIN_WRAP_WIDTH);
    assert_eq!(clamp_wrap_width_pure(u32::MAX), MAX_WRAP_WIDTH);
    assert!(matches!(
        validate_wrap_width(0),
        Err(TextI18nBoundsError::WrapWidthOutOfBounds { .. })
    ));

    assert_eq!(clamp_bidi_run_cap_pure(0), MIN_BIDI_RUNS);
    assert_eq!(clamp_bidi_run_cap_pure(u32::MAX), MAX_BIDI_RUNS);
    assert!(matches!(
        validate_bidi_run_cap(MAX_BIDI_RUNS + 1),
        Err(TextI18nBoundsError::BidiRunCapOutOfBounds { .. })
    ));

    let adm = admit_bidi_runs_bounded_pure(500, MAX_BIDI_RUNS);
    assert_eq!(adm.accepted, MAX_BIDI_RUNS);
    assert_eq!(adm.accepted + adm.truncated, 500);

    let text = "a\u{00E9}\u{0915}\u{094D}\u{0937}\u{1F600}";
    for limit in 0..=text.len() + 2 {
        let prefix = truncate_utf8_safe(text, limit);
        assert!(prefix.len() <= limit);
        assert!(text.is_char_boundary(prefix.len()));
    }
}
