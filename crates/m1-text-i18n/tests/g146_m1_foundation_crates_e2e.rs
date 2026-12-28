#![forbid(unsafe_code)]
//! G146.39 end-to-end QA suite for `m1-text-i18n`:
//! - Locale parsing, RTL direction, bidi-run ceiling clamping, and scalar-safe UTF-8 truncation

use m1_text_i18n::{
    Locale, MAX_BIDI_RUNS, TextDirection, admit_bidi_runs_bounded_pure, clamp_bidi_run_cap_pure,
    truncate_utf8_safe,
};

#[test]
fn text_i18n_locale_rtl_bidi_caps_and_utf8_boundaries_hold() {
    assert_eq!(
        Locale::parse_bcp47("ar-SA").unwrap().direction(),
        TextDirection::Rtl
    );
    assert_eq!(
        Locale::parse_bcp47("he-IL").unwrap().direction(),
        TextDirection::Rtl
    );
    assert!(Locale::parse_bcp47("../etc/passwd").is_err());

    assert_eq!(clamp_bidi_run_cap_pure(u32::MAX), MAX_BIDI_RUNS);
    let adm = admit_bidi_runs_bounded_pure(500, MAX_BIDI_RUNS);
    assert_eq!(adm.accepted, MAX_BIDI_RUNS);
    assert_eq!(adm.accepted + adm.truncated, 500);

    let sample = "A\u{00E9}\u{0915}\u{094D}\u{0937}\u{1F600}";
    for limit in 0..=sample.len() + 1 {
        let prefix = truncate_utf8_safe(sample, limit);
        assert!(prefix.len() <= limit);
        assert!(sample.is_char_boundary(prefix.len()));
    }
}
