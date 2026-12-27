//! Integration tests for `m1_text_i18n::glyph_run_and_wrap_bounds`.

use m1_text_i18n::{
    BidiRunHeader, DEFAULT_MAX_BIDI_RUNS, DEFAULT_WRAP_WIDTH, MAX_BIDI_RUNS, MAX_WRAP_WIDTH,
    MIN_BIDI_RUNS, MIN_WRAP_WIDTH, TEXT_I18N_BOUNDS_KANI_HARNESS_COUNT, TextDirection,
    TextI18nBoundsError, admit_bidi_runs_bounded_pure, clamp_bidi_run_cap_pure,
    clamp_wrap_width_pure, truncate_utf8_safe, utf8_safe_prefix_len_pure, utf8_safe_prefix_offset,
    validate_bidi_run_cap, validate_wrap_width,
};

#[test]
fn exported_wrap_and_bidi_bounds_match_spec() {
    assert_eq!(TEXT_I18N_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_WRAP_WIDTH, 1);
    assert_eq!(DEFAULT_WRAP_WIDTH, 80);
    assert_eq!(MAX_WRAP_WIDTH, 4_096);
    assert_eq!(MIN_BIDI_RUNS, 1);
    assert_eq!(DEFAULT_MAX_BIDI_RUNS, 64);
    assert_eq!(MAX_BIDI_RUNS, 256);

    assert_eq!(clamp_wrap_width_pure(0), MIN_WRAP_WIDTH);
    assert_eq!(clamp_wrap_width_pure(99_999), MAX_WRAP_WIDTH);
    assert_eq!(
        validate_wrap_width(0),
        Err(TextI18nBoundsError::WrapWidthOutOfBounds {
            width: 0,
            min: MIN_WRAP_WIDTH,
            max: MAX_WRAP_WIDTH,
        })
    );
    assert_eq!(clamp_bidi_run_cap_pure(0), MIN_BIDI_RUNS);
    assert_eq!(clamp_bidi_run_cap_pure(9_999), MAX_BIDI_RUNS);
    assert!(validate_bidi_run_cap(0).is_err());

    let adm = admit_bidi_runs_bounded_pure(500, 300);
    assert_eq!(adm.effective_cap, MAX_BIDI_RUNS);
    assert_eq!(adm.accepted, MAX_BIDI_RUNS);
    assert_eq!(adm.truncated, 500 - MAX_BIDI_RUNS);
    assert_eq!(adm.accepted + adm.truncated, 500);

    let header = BidiRunHeader::new_clamped(TextDirection::Rtl, 0, 999);
    assert!(header.is_valid());
    assert_eq!(header.direction, TextDirection::Rtl);
    assert_eq!(header.wrap_width, MIN_WRAP_WIDTH);
    assert_eq!(header.max_runs, MAX_BIDI_RUNS);
}

#[test]
fn utf8_truncation_preserves_multibyte_boundaries_across_scripts() {
    let text = "Hello \u{0645}\u{0631}\u{062D}\u{0628}\u{0627} \u{65E5}\u{672C}\u{8A9E}";
    for limit in 0..=(text.len() + 4) {
        let len = utf8_safe_prefix_len_pure(text, limit);
        assert!(len <= limit);
        assert!(len <= text.len());
        assert!(text.is_char_boundary(len));
        assert_eq!(utf8_safe_prefix_offset(text, limit).as_usize(), len);
        assert_eq!(truncate_utf8_safe(text, limit).len(), len);
    }
}
