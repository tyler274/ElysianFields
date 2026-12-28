#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-mtg-cr` covering section/subrule bounds,
//! canonical bijective sort-key ordering, and parser error guards.

use ef_mtg_cr::{
    ComprehensiveRules, CrBoundsError, CrError, MAX_CR_SECTION_NUMBER, MAX_CR_SUBRULE_ORDINAL,
    MIN_CR_SECTION_NUMBER, RuleNumber, canonical_sort_key_for_rule, clamp_cr_section_pure,
    clamp_cr_subrule_pure, validate_rule_number_bounds_pure,
};

#[test]
fn cr_bounds_and_canonical_sort_keys_stay_strictly_ordered() {
    assert_eq!(clamp_cr_section_pure(0), MIN_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_section_pure(u16::MAX), MAX_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_subrule_pure(0), 1);
    assert_eq!(clamp_cr_subrule_pure(u16::MAX), MAX_CR_SUBRULE_ORDINAL);

    let bad_letter = RuleNumber {
        major: 613,
        sub: None,
        letter: Some('a'),
    };
    assert_eq!(
        validate_rule_number_bounds_pure(bad_letter),
        Err(CrBoundsError::InvalidSubruleLetter { letter: b'a' })
    );

    let r1 = RuleNumber {
        major: 613,
        sub: Some(1),
        letter: Some('a'),
    };
    let r2 = RuleNumber {
        major: 613,
        sub: Some(1),
        letter: Some('b'),
    };
    let r3 = RuleNumber {
        major: 704,
        sub: Some(5),
        letter: None,
    };
    let k1 = canonical_sort_key_for_rule(r1).expect("k1");
    let k2 = canonical_sort_key_for_rule(r2).expect("k2");
    let k3 = canonical_sort_key_for_rule(r3).expect("k3");
    assert!(k1 < k2 && k2 < k3);
}

#[test]
fn parser_rejects_empty_missing_date_and_duplicate_rules() {
    assert!(matches!(
        ComprehensiveRules::parse("   "),
        Err(CrError::EmptyInput)
    ));
    assert!(matches!(
        ComprehensiveRules::parse("100. General\n100.1. Rule text.\n"),
        Err(CrError::MissingEffectiveDate)
    ));
    let dup = "These rules are effective as of November 6, 2026.\n100. General\n100.1. First.\n100.1. Second.\n";
    assert!(matches!(
        ComprehensiveRules::parse(dup),
        Err(CrError::DuplicateRule { .. })
    ));
}
