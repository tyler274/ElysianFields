#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::str::FromStr;

use ef_mtg_cr::{
    ComprehensiveRules, CrBoundsError, CrError, KeywordIndex, MAX_CR_SECTION_NUMBER,
    MAX_CR_SUBRULE_ORDINAL, MIN_CR_SECTION_NUMBER, MIN_CR_SUBRULE_ORDINAL, RuleEntry, RuleNumber,
    RuleSection, canonical_rule_sort_key_pure, canonical_sort_key_for_rule, clamp_cr_section_pure,
    clamp_cr_subrule_pure, validate_cr_section_pure, validate_cr_subrule_pure,
    validate_rule_number_bounds_pure,
};

#[test]
fn section_mapping_rule_number_parsing_and_overflow_bounds() {
    assert_eq!(RuleSection::from_section_number(0), None);
    assert_eq!(RuleSection::from_section_number(10), None);
    assert_eq!(RuleSection::from_section_number(u16::MAX), None);

    for (idx, section) in RuleSection::ALL.iter().copied().enumerate() {
        let sec_num = (idx as u16) + 1;
        assert_eq!(RuleSection::from_section_number(sec_num), Some(section));
        let base = section.base_major();
        assert_eq!(base, sec_num * 100);
        assert_eq!(RuleSection::from_major(base), Some(section));
        assert_eq!(RuleSection::from_major(base + 99), Some(section));
        assert_eq!(RuleNumber::major(base).section(), Some(section));
        assert_eq!(section.to_string(), section.title());
        assert!(section.title().is_ascii());
    }

    assert_eq!(RuleSection::from_major(0), None);
    assert_eq!(RuleSection::from_major(99), None);
    assert_eq!(RuleSection::from_major(1000), None);
    assert_eq!(RuleSection::from_major(u16::MAX), None);
    assert_eq!(RuleNumber::major(99).section(), None);
    assert_eq!(RuleNumber::major(1000).section(), None);

    // Numeric u16 overflow in subrule component produces RuleNumberOverflow.
    assert!(matches!(
        RuleNumber::from_str("601.99999"),
        Err(CrError::RuleNumberOverflow { .. })
    ));
    // Below-100 three-digit major, leading/trailing whitespace, uppercase letter.
    for bad in ["099", "000", " 100", "100 ", "601.2Z", "601.2\u{00e9}"] {
        assert!(
            matches!(
                RuleNumber::from_str(bad),
                Err(CrError::InvalidRuleNumber { .. })
            ),
            "expected InvalidRuleNumber for `{bad}`"
        );
    }

    // Exact bounds checks for validate_rule_number_bounds_pure and sort keys.
    assert_eq!(
        validate_cr_section_pure(MIN_CR_SECTION_NUMBER - 1),
        Err(CrBoundsError::SectionOutOfRange {
            major: MIN_CR_SECTION_NUMBER - 1
        })
    );
    assert_eq!(
        validate_cr_section_pure(MAX_CR_SECTION_NUMBER + 1),
        Err(CrBoundsError::SectionOutOfRange {
            major: MAX_CR_SECTION_NUMBER + 1
        })
    );
    assert_eq!(
        validate_cr_subrule_pure(MIN_CR_SUBRULE_ORDINAL - 1),
        Err(CrBoundsError::SubruleOutOfRange {
            sub: MIN_CR_SUBRULE_ORDINAL - 1
        })
    );
    assert_eq!(
        validate_cr_subrule_pure(MAX_CR_SUBRULE_ORDINAL + 1),
        Err(CrBoundsError::SubruleOutOfRange {
            sub: MAX_CR_SUBRULE_ORDINAL + 1
        })
    );
    assert_eq!(
        clamp_cr_section_pure(MIN_CR_SECTION_NUMBER - 1),
        MIN_CR_SECTION_NUMBER
    );
    assert_eq!(
        clamp_cr_section_pure(MAX_CR_SECTION_NUMBER + 500),
        MAX_CR_SECTION_NUMBER
    );
    assert_eq!(
        clamp_cr_subrule_pure(MIN_CR_SUBRULE_ORDINAL - 1),
        MIN_CR_SUBRULE_ORDINAL
    );
    assert_eq!(
        clamp_cr_subrule_pure(MAX_CR_SUBRULE_ORDINAL + 1),
        MAX_CR_SUBRULE_ORDINAL
    );
    assert_eq!(
        validate_rule_number_bounds_pure(RuleNumber::letter(601, 2, 'A')),
        Err(CrBoundsError::InvalidSubruleLetter { letter: b'A' })
    );
    assert_eq!(
        validate_rule_number_bounds_pure(RuleNumber::sub(601, MAX_CR_SUBRULE_ORDINAL + 1)),
        Err(CrBoundsError::SubruleOutOfRange {
            sub: MAX_CR_SUBRULE_ORDINAL + 1
        })
    );
    assert_eq!(
        validate_rule_number_bounds_pure(RuleNumber::sub(702, 196)),
        Ok(RuleNumber::sub(702, 196))
    );
    assert_eq!(
        validate_rule_number_bounds_pure(RuleNumber::major(99)),
        Err(CrBoundsError::SectionOutOfRange { major: 99 })
    );

    // Canonical sort keys strictly preserve boundary ordering across sub and major transitions.
    let ordered = [
        RuleNumber::major(100),
        RuleNumber::sub(100, 1),
        RuleNumber::letter(100, 1, 'a'),
        RuleNumber::letter(100, 1, 'z'),
        RuleNumber::sub(100, 2),
        RuleNumber::letter(100, 99, 'z'),
        RuleNumber::sub(100, 100),
        RuleNumber::letter(100, 196, 'a'),
        RuleNumber::letter(100, 999, 'z'),
        RuleNumber::major(101),
        RuleNumber::letter(999, 999, 'z'),
    ];
    let keys: Vec<u32> = ordered
        .into_iter()
        .map(|r| canonical_sort_key_for_rule(r).expect("valid bounded rule"))
        .collect();
    for pair in keys.windows(2) {
        assert!(pair[0] < pair[1], "sort keys must be strictly ascending");
    }
    for pair in ordered.windows(2) {
        assert!(pair[0] < pair[1], "RuleNumber Ord must match sort keys");
    }
    // Out-of-range inputs clamp deterministically in canonical_rule_sort_key_pure.
    assert_eq!(
        canonical_rule_sort_key_pure(0, 0, 0),
        canonical_rule_sort_key_pure(100, 0, 0)
    );
    assert_eq!(
        canonical_rule_sort_key_pure(u16::MAX, u16::MAX, u8::MAX),
        canonical_rule_sort_key_pure(999, 999, 26)
    );
}

#[test]
fn parser_extended_rules_glossary_eof_duplicates_and_keyword_index() {
    let doc = "\u{feff}These rules are effective as of November 6, 2026.\r\n\
Contents\r\n\
100. Ignored TOC Entry\r\n\
Credits\r\n\
7. Additional Rules\r\n\
701. Keyword Actions\r\n\
701.1. Skipped intro.\r\n\
701.2. Tap\r\n\
701.2a Detail skipped from index.\r\n\
701.3.    \r\n\
702. Keyword Abilities\r\n\
702.1. Skipped intro.\r\n\
702.2. Flying\r\n\
704. State-Based Actions\r\n\
704.5. Root SBA.\r\n\
704.5aa First extended line.\r\n\
Continuation line.\r\n\
Example: \r\n\
Example: Extended example.\r\n\
Glossary\r\n\
Alpha Term\r\n\
Line one.\r\n\
Line two.\r\n";

    let cr1 = ComprehensiveRules::parse(doc).expect("parse synthetic doc");
    let cr2 = ComprehensiveRules::parse(doc).expect("re-parse synthetic doc");
    assert_eq!(cr1, cr2, "parsing must be strictly deterministic");
    assert_eq!(cr1.effective_date, "November 6, 2026");
    assert!(
        cr1.get_rule(RuleNumber::major(100)).is_none(),
        "TOC skipped"
    );

    let ext = cr1.get_extended_rule("704.5aa").expect("extended rule");
    assert_eq!(ext.parent, RuleNumber::sub(704, 5));
    assert_eq!(ext.suffix, "aa");
    assert_eq!(ext.text, "First extended line.\nContinuation line.");
    assert_eq!(ext.examples, vec!["Extended example."]);

    // Glossary term at EOF without trailing Credits flushes cleanly.
    assert_eq!(
        cr1.glossary_lookup("  alpha term  "),
        Some("Line one.\nLine two.")
    );
    assert_eq!(cr1.glossary_lookup("Missing"), None);

    // KeywordIndex skips x.1, lettered subrules, and empty titles.
    assert_eq!(cr1.keyword_actions(), vec!["Tap"]);
    assert_eq!(cr1.keyword_abilities(), vec!["Flying"]);

    // Missing major / section return empty iterators.
    assert_eq!(cr1.rules_under(999).count(), 0);
    assert_eq!(cr1.rules_in_section(RuleSection::GameConcepts).count(), 0);

    // Duplicate extended rule returns DuplicateExtendedRule.
    let dup_ext = "These rules are effective as of November 6, 2026.\n\
                   7. Additional Rules\n\
                   704.5aa First.\n\
                   704.5aa Second.\n";
    assert!(matches!(
        ComprehensiveRules::parse(dup_ext),
        Err(CrError::DuplicateExtendedRule { code, .. }) if code == "704.5aa"
    ));

    // Direct KeywordIndex check with empty map.
    let empty_idx = KeywordIndex::from_rules(&BTreeMap::<RuleNumber, RuleEntry>::new());
    assert!(empty_idx.action_names().is_empty());
    assert!(empty_idx.ability_names().is_empty());
}

#[test]
fn official_cr_index_determinism_and_subrule_ordinal_audit() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/rules/MagicCompRules-20261106.txt"
    );
    let raw = std::fs::read_to_string(path).expect("official CR readable");
    let cr_a = ComprehensiveRules::parse(&raw).expect("parse official CR a");
    let cr_b = ComprehensiveRules::parse(&raw).expect("parse official CR b");
    assert_eq!(cr_a, cr_b, "official CR parse must be deterministic");

    // Verify every single rule in official CR passes bounds validation and
    // yields a strictly ascending canonical sort key.
    let mut prev_key: Option<u32> = None;
    let mut max_seen_sub: u16 = 0;
    for (num, entry) in &cr_a.rules {
        assert_eq!(entry.number, *num);
        assert!(num.section().is_some());
        if let Some(sub) = num.sub {
            assert_eq!(validate_cr_subrule_pure(sub), Ok(sub));
            max_seen_sub = max_seen_sub.max(sub);
        }
        assert_eq!(validate_rule_number_bounds_pure(*num), Ok(*num));
        let key = canonical_sort_key_for_rule(*num).expect("official rule within bounds");
        if let Some(prev) = prev_key {
            assert!(
                prev < key,
                "official CR sort keys must be strictly ascending"
            );
        }
        prev_key = Some(key);
    }

    // Confirm high-numbered keyword subrules (e.g. CR 702.196) are covered, while
    // ordinals strictly above MAX_CR_SUBRULE_ORDINAL still fail closed.
    assert!(max_seen_sub >= 196);
    assert_eq!(
        validate_cr_subrule_pure(MAX_CR_SUBRULE_ORDINAL + 1),
        Err(CrBoundsError::SubruleOutOfRange {
            sub: MAX_CR_SUBRULE_ORDINAL + 1
        })
    );

    // Also audit extended_rules have non-empty suffix >= 2 lowercase ASCII bytes.
    for (code, ext) in &cr_a.extended_rules {
        assert_eq!(ext.code, *code);
        assert!(ext.suffix.len() >= 2);
        assert!(ext.suffix.bytes().all(|b| b.is_ascii_lowercase()));
        assert!(ext.parent.sub.is_some());
    }

    assert!(!cr_a.extended_rules.is_empty());
}
