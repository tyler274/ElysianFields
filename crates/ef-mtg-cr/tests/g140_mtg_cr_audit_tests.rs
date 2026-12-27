#![forbid(unsafe_code)]

use ef_mtg_cr::{
    ComprehensiveRules, CrBoundsError, CrError, RuleNumber, validate_rule_number_bounds_pure,
};

#[test]
fn non_ascii_subrule_letter_does_not_truncate_to_ascii() {
    // U+0161 ('s' with caron) has low byte 0x61 ('a'); must not alias b'a'.
    let bad_with_sub = RuleNumber::letter(601, 2, '\u{0161}');
    assert_eq!(
        validate_rule_number_bounds_pure(bad_with_sub),
        Err(CrBoundsError::InvalidSubruleLetter { letter: u8::MAX })
    );

    let bad_without_sub = RuleNumber {
        major: 601,
        sub: None,
        letter: Some('\u{0161}'),
    };
    assert_eq!(
        validate_rule_number_bounds_pure(bad_without_sub),
        Err(CrBoundsError::InvalidSubruleLetter { letter: u8::MAX })
    );

    // ASCII uppercase byte is preserved verbatim.
    assert_eq!(
        validate_rule_number_bounds_pure(RuleNumber::letter(601, 2, 'Z')),
        Err(CrBoundsError::InvalidSubruleLetter { letter: b'Z' })
    );
}

#[test]
fn prose_continuation_starting_with_rule_prefix_does_not_abort_parse() {
    let doc = "These rules are effective as of November 6, 2026.\n\
               1. Game Concepts\n\
               100. General\n\
               100.1. Primary rule text.\n\
               100.1, see also below.\n\
               100.2: colon continuation line.\n\
               100.foo prose line.\n\
               100.2. Next valid rule.\n";

    let cr = ComprehensiveRules::parse(doc).expect("continuation lines should not fail parse");
    let r100_1 = cr.get_rule(RuleNumber::sub(100, 1)).expect("100.1 present");
    assert!(r100_1.text.contains("100.1, see also below."));
    assert!(r100_1.text.contains("100.2: colon continuation line."));
    assert!(r100_1.text.contains("100.foo prose line."));
    assert!(cr.get_rule(RuleNumber::sub(100, 2)).is_some());
}

#[test]
fn overflowed_subrule_number_still_fails_closed() {
    let doc = "These rules are effective as of November 6, 2026.\n\
               1. Game Concepts\n\
               601.99999. Overflowing subrule.\n";

    assert!(matches!(
        ComprehensiveRules::parse(doc),
        Err(CrError::RuleNumberOverflow { .. })
    ));
}

#[test]
fn rule_number_from_str_agrees_with_bounds_validator_on_subrule_range() {
    assert!("601.0".parse::<RuleNumber>().is_err());
    assert!("601.0a".parse::<RuleNumber>().is_err());
    assert!("601.1000".parse::<RuleNumber>().is_err());

    let ok = "601.1a".parse::<RuleNumber>().expect("valid rule number");
    assert_eq!(validate_rule_number_bounds_pure(ok), Ok(ok));
    let max_ok = "702.999".parse::<RuleNumber>().expect("valid max subrule");
    assert_eq!(validate_rule_number_bounds_pure(max_ok), Ok(max_ok));
}
