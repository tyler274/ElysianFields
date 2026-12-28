#![forbid(unsafe_code)]

//! G143 QA verifying Comprehensive Rules section/subrule bounds, canonical
//! strictly monotonic sort keys, and synthetic rule parsing/lookup invariants.

use ef_mtg_cr::{
    ComprehensiveRules, CrBoundsError, MAX_CR_SECTION_NUMBER, MAX_CR_SUBRULE_ORDINAL,
    MIN_CR_SECTION_NUMBER, MIN_CR_SUBRULE_ORDINAL, RuleNumber, RuleSection,
    canonical_rule_sort_key_pure, canonical_sort_key_for_rule, clamp_cr_section_pure,
    clamp_cr_subrule_pure, validate_cr_section_pure, validate_cr_subrule_pure,
    validate_rule_number_bounds_pure,
};

#[test]
fn cr_section_subrule_bounds_and_monotonic_sort_keys_hold() {
    assert_eq!(clamp_cr_section_pure(0), MIN_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_section_pure(u16::MAX), MAX_CR_SECTION_NUMBER);
    assert_eq!(clamp_cr_subrule_pure(0), MIN_CR_SUBRULE_ORDINAL);
    assert_eq!(clamp_cr_subrule_pure(u16::MAX), MAX_CR_SUBRULE_ORDINAL);

    assert_eq!(
        validate_cr_section_pure(99),
        Err(CrBoundsError::SectionOutOfRange { major: 99 })
    );
    assert_eq!(
        validate_cr_section_pure(1000),
        Err(CrBoundsError::SectionOutOfRange { major: 1000 })
    );
    assert_eq!(
        validate_cr_subrule_pure(0),
        Err(CrBoundsError::SubruleOutOfRange { sub: 0 })
    );
    assert_eq!(
        validate_cr_subrule_pure(1000),
        Err(CrBoundsError::SubruleOutOfRange { sub: 1000 })
    );

    let bad_letter = RuleNumber {
        major: 704,
        sub: None,
        letter: Some('a'),
    };
    assert!(matches!(
        validate_rule_number_bounds_pure(bad_letter),
        Err(CrBoundsError::InvalidSubruleLetter { .. })
    ));

    let k_major = canonical_sort_key_for_rule(RuleNumber::major(613)).expect("valid 613");
    let k_sub = canonical_sort_key_for_rule(RuleNumber::sub(613, 1)).expect("valid 613.1");
    let k_a = canonical_sort_key_for_rule(RuleNumber::letter(613, 1, 'a')).expect("valid 613.1a");
    let k_b = canonical_sort_key_for_rule(RuleNumber::letter(613, 1, 'b')).expect("valid 613.1b");
    let k_next = canonical_sort_key_for_rule(RuleNumber::major(704)).expect("valid 704");
    assert!(k_major < k_sub && k_sub < k_a && k_a < k_b && k_b < k_next);
    assert_eq!(canonical_rule_sort_key_pure(613, 1, 1), k_a);
    assert_eq!(
        RuleSection::from_major(903),
        Some(RuleSection::CasualVariants)
    );
    assert_eq!(
        RuleSection::from_major(704),
        Some(RuleSection::AdditionalRules)
    );
    assert_eq!(RuleSection::from_major(99), None);
}

#[test]
fn synthetic_cr_document_parses_and_resolves_rules_deterministically() {
    let sample = "\
These rules are effective as of November 6, 2026.

Credits

6. Spells, Abilities, and Effects

613. Interaction of Continuous Effects
613.1. The values of an object's characteristics are determined by starting with the actual object.
613.4b. Effects that set base power and toughness apply in layer 7b.

7. Additional Rules

704. State-Based Actions
704.5f. If a creature has toughness 0 or less, it's put into its owner's graveyard.

Glossary
";
    let cr_a = ComprehensiveRules::parse(sample).expect("parse synthetic CR");
    let cr_b = ComprehensiveRules::parse(sample).expect("deterministic re-parse");
    let r_613_1 = cr_a
        .get_rule(RuleNumber::sub(613, 1))
        .expect("613.1 must exist");
    assert_eq!(Some(r_613_1), cr_b.get_rule(RuleNumber::sub(613, 1)));
    assert!(r_613_1.text.contains("actual object"));
    assert!(cr_a.get_rule(RuleNumber::letter(704, 5, 'f')).is_some());
    assert!(cr_a.get_rule(RuleNumber::major(999)).is_none());
}
