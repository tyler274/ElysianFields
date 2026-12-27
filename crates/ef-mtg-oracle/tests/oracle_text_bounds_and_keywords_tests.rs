//! Integration tests for MTG oracle text bounds and safe keyword extraction.

use ef_mtg_oracle::{
    ExtractedKeywordKind, MAX_ORACLE_BYTES, ORACLE_AUDIT_KANI_HARNESS_COUNT, OracleTextBoundsError,
    extract_keywords_bounded, validate_oracle_text_bounds,
};

#[test]
fn oracle_bounds_reject_oversized_control_chars_bidi_and_unbalanced_delimiters() {
    let huge = "a".repeat(MAX_ORACLE_BYTES + 1);
    assert!(matches!(
        validate_oracle_text_bounds(&huge),
        Err(OracleTextBoundsError::TextTooLarge { .. })
    ));

    assert!(matches!(
        validate_oracle_text_bounds("Flying\u{0007}"),
        Err(OracleTextBoundsError::ForbiddenControlChar {
            codepoint: 0x07,
            ..
        })
    ));

    assert!(matches!(
        validate_oracle_text_bounds("Flying\u{202E}Haste"),
        Err(OracleTextBoundsError::ForbiddenControlChar {
            codepoint: 0x202E,
            ..
        })
    ));

    assert_eq!(
        validate_oracle_text_bounds("{2}{W"),
        Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: '{' })
    );
    assert_eq!(
        validate_oracle_text_bounds("Ward {2})"),
        Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: ')' })
    );
    assert_eq!(ORACLE_AUDIT_KANI_HARNESS_COUNT, 2);
}

#[test]
fn safe_keyword_extraction_handles_multibyte_utf8_reminder_text_and_param_bounds() {
    let text = "Flying, vigilance (Reminder: ignores \u{201C}reach\u{201D} and flying)\nWard {2}, toxic 3\n{T}: Add {W}.";
    let report = extract_keywords_bounded(text).expect("valid oracle text extracts cleanly");
    assert_eq!(report.bounds.line_count, 3);
    assert_eq!(report.bounds.symbol_count, 3);
    assert_eq!(
        report.keywords,
        vec![
            ExtractedKeywordKind::Flying,
            ExtractedKeywordKind::Toxic { value: 3 },
            ExtractedKeywordKind::Vigilance,
            ExtractedKeywordKind::Ward { cost: 2 },
        ]
    );

    let bad_param = extract_keywords_bounded("Annihilator 999")
        .expect_err("parameter > MAX_KEYWORD_PARAM fails closed");
    assert_eq!(
        bad_param,
        OracleTextBoundsError::ParameterOutOfBounds {
            keyword: "annihilator",
            value: 999,
            max_allowed: 100,
        }
    );
}
