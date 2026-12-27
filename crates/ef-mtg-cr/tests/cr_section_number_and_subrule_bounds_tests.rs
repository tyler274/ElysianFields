use ef_mtg_cr::{
    CR_BOUNDS_KANI_HARNESS_COUNT, CrBoundsError, MAX_CR_SECTION_NUMBER, MAX_CR_SUBRULE_ORDINAL,
    MIN_CR_SECTION_NUMBER, MIN_CR_SUBRULE_ORDINAL, RuleNumber, canonical_sort_key_for_rule,
    clamp_cr_section_pure, clamp_cr_subrule_pure, validate_cr_section_pure,
    validate_cr_subrule_pure, validate_rule_number_bounds_pure,
};

#[test]
fn section_and_subrule_bounds_validate_and_clamp() {
    assert_eq!(CR_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_cr_section_pure(0), MIN_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_section_pure(1500), MAX_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_subrule_pure(0), MIN_CR_SUBRULE_ORDINAL);
    assert_eq!(clamp_cr_subrule_pure(1500), MAX_CR_SUBRULE_ORDINAL);

    assert_eq!(
        validate_cr_section_pure(99),
        Err(CrBoundsError::SectionOutOfRange { major: 99 })
    );
    assert_eq!(validate_cr_section_pure(613), Ok(613));
    assert_eq!(
        validate_cr_subrule_pure(0),
        Err(CrBoundsError::SubruleOutOfRange { sub: 0 })
    );
    assert_eq!(
        validate_cr_subrule_pure(1000),
        Err(CrBoundsError::SubruleOutOfRange { sub: 1000 })
    );
    assert_eq!(validate_cr_subrule_pure(10), Ok(10));
    assert_eq!(validate_cr_subrule_pure(196), Ok(196));

    let bad_letter = RuleNumber {
        major: 613,
        sub: None,
        letter: Some('a'),
    };
    assert_eq!(
        validate_rule_number_bounds_pure(bad_letter),
        Err(CrBoundsError::InvalidSubruleLetter { letter: b'a' })
    );
}

#[test]
fn canonical_sort_keys_match_cr_order() {
    let rules = [
        RuleNumber::major(100),
        RuleNumber::sub(601, 2),
        RuleNumber::letter(601, 2, 'a'),
        RuleNumber::letter(601, 2, 'b'),
        RuleNumber::sub(613, 8),
        RuleNumber::letter(903, 10, 'a'),
    ];
    let mut keys = Vec::new();
    for rule in rules {
        keys.push(canonical_sort_key_for_rule(rule).expect("valid CR rule number"));
    }
    for pair in keys.windows(2) {
        assert!(pair[0] < pair[1], "keys must be strictly ascending");
    }
}
