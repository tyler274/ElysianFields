//! G146.66 E2E tests for `ef-mtg-cr`.
//!
//! Covers CR section/subrule clamping, bijective canonical sort-key ordering,
//! and parser fail-closed rejections on empty/headerless/duplicate inputs.

#![forbid(unsafe_code)]

use ef_mtg_cr::{
    ComprehensiveRules, CrBoundsError, CrError, MAX_CR_SECTION_NUMBER, MAX_CR_SUBRULE_ORDINAL,
    MIN_CR_SECTION_NUMBER, RuleNumber, canonical_sort_key_for_rule, clamp_cr_section_pure,
    clamp_cr_subrule_pure, validate_rule_number_bounds_pure,
};

#[test]
fn cr_bounds_sort_keys_and_parser_rejections_hold() {
    assert_eq!(clamp_cr_section_pure(0), MIN_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_section_pure(u16::MAX), MAX_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_subrule_pure(0), 1);
    assert_eq!(clamp_cr_subrule_pure(u16::MAX), MAX_CR_SUBRULE_ORDINAL);

    assert_eq!(
        validate_rule_number_bounds_pure(RuleNumber {
            major: 704,
            sub: None,
            letter: Some('a'),
        }),
        Err(CrBoundsError::InvalidSubruleLetter { letter: b'a' })
    );

    let k1 = canonical_sort_key_for_rule(RuleNumber {
        major: 613,
        sub: Some(1),
        letter: Some('a'),
    })
    .expect("k1");
    let k2 = canonical_sort_key_for_rule(RuleNumber {
        major: 613,
        sub: Some(1),
        letter: Some('b'),
    })
    .expect("k2");
    assert!(k1 < k2);

    assert!(matches!(
        ComprehensiveRules::parse(""),
        Err(CrError::EmptyInput)
    ));
    assert!(matches!(
        ComprehensiveRules::parse("100. General\n100.1. Text.\n"),
        Err(CrError::MissingEffectiveDate)
    ));
    let dup =
        "These rules are effective as of November 6, 2026.\n100. General\n100.1. A.\n100.1. B.\n";
    assert!(matches!(
        ComprehensiveRules::parse(dup),
        Err(CrError::DuplicateRule { .. })
    ));
}
