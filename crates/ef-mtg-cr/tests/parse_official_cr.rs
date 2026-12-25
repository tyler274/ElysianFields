//! Integration and unit tests against the checked-in official Comprehensive Rules.

use std::str::FromStr;

use ef_mtg_cr::{ComprehensiveRules, CrError, RuleEntry, RuleNumber, RuleSection};

const OFFICIAL_CR_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/rules/MagicCompRules-20261106.txt"
);

fn load_official_cr() -> ComprehensiveRules {
    let raw = std::fs::read_to_string(OFFICIAL_CR_PATH)
        .expect("official Comprehensive Rules file should be readable");
    ComprehensiveRules::parse(&raw).expect("official Comprehensive Rules should parse cleanly")
}

#[test]
fn parses_official_effective_date_and_all_sections() {
    let cr = load_official_cr();

    assert_eq!(cr.effective_date, "November 6, 2026");
    assert_eq!(cr.sections.len(), 9);
    for section in RuleSection::ALL {
        assert!(
            cr.sections.contains_key(&section),
            "missing section {section:?}"
        );
        assert!(
            cr.rules_in_section(section).next().is_some(),
            "section {section:?} should contain rules"
        );
    }
    assert_eq!(
        RuleSection::from_major(100),
        Some(RuleSection::GameConcepts)
    );
    assert_eq!(
        RuleSection::from_major(613),
        Some(RuleSection::SpellsAbilitiesAndEffects)
    );
    assert_eq!(
        RuleSection::from_major(903),
        Some(RuleSection::CasualVariants)
    );
    assert_eq!(RuleSection::from_major(99), None);
    assert_eq!(RuleSection::CasualVariants.title(), "Casual Variants");
}

#[test]
fn verifies_key_rules_and_extended_subrule() {
    let cr = load_official_cr();

    for spec in ["601.2", "613.1", "704.5", "903.3", "903.10a"] {
        let num = RuleNumber::from_str(spec).expect("valid rule number");
        let entry = cr.get_rule(num).expect("rule must exist");
        assert!(
            !entry.text.is_empty(),
            "rule {spec} text should be non-empty"
        );
    }

    let r903_10a = cr
        .get_rule(RuleNumber::letter(903, 10, 'a'))
        .expect("903.10a must exist");
    assert!(
        r903_10a.text.contains("21") && r903_10a.text.contains("combat damage"),
        "expected 903.10a to describe 21 commander combat damage, got: {}",
        r903_10a.text
    );

    // Lettered subrule with trailing dot in official file (`119.1d.`).
    assert!(cr.get_rule(RuleNumber::letter(119, 1, 'd')).is_some());

    // Multi-letter subrule preserved cleanly in extended_rules.
    let ext = cr
        .get_extended_rule("704.5aa")
        .expect("704.5aa should be preserved in extended_rules");
    assert_eq!(ext.parent, RuleNumber::sub(704, 5));
    assert_eq!(ext.suffix, "aa");
    assert!(!ext.text.is_empty());

    // Attached Example: lines preserved on rules.
    let r702_1a = cr
        .get_rule(RuleNumber::letter(702, 1, 'a'))
        .expect("702.1a must exist");
    assert!(
        !r702_1a.examples.is_empty(),
        "702.1a should retain its Example: entry"
    );

    // Multi-paragraph continuation line preserved on 205.4c.
    let r205_4c = cr
        .get_rule(RuleNumber::letter(205, 4, 'c'))
        .expect("205.4c must exist");
    assert!(
        r205_4c.text.contains("Eighth Edition"),
        "205.4c continuation paragraph should be preserved"
    );
}

#[test]
fn verifies_rules_under_counts_and_ordering() {
    let cr = load_official_cr();

    for major in [903, 613, 704, 601] {
        let entries: Vec<_> = cr.rules_under(major).collect();
        assert!(
            !entries.is_empty(),
            "rules_under({major}) should return entries"
        );
        assert!(entries.iter().all(|e| e.number.major == major));
    }

    // Numeric ordering: 903.2 precedes 903.10.
    assert!(RuleNumber::sub(903, 2) < RuleNumber::sub(903, 10));
    assert!(RuleNumber::sub(903, 10) < RuleNumber::letter(903, 10, 'a'));
}

#[test]
fn verifies_glossary_lookups_and_keywords() {
    let cr = load_official_cr();

    for term in ["Commander", "commander", "STACK", "layer"] {
        let def = cr
            .glossary_lookup(term)
            .expect("glossary term should be found");
        assert!(!def.is_empty(), "glossary definition for {term} was empty");
    }
    assert!(cr.glossary_lookup("NonexistentSyntheticTermXYZ").is_none());

    let abilities = cr.keyword_abilities();
    let actions = cr.keyword_actions();
    assert!(abilities.iter().any(|k| k == "Flying"));
    assert!(abilities.iter().any(|k| k == "Trample"));
    assert!(actions.iter().any(|k| k == "Sacrifice"));
    assert!(actions.iter().any(|k| k.contains("Tap")));
}

#[test]
fn verifies_serde_json_round_trip_and_display_from_str() {
    let cr = load_official_cr();
    for spec in ["100", "601.2", "903.10a"] {
        let parsed = RuleNumber::from_str(spec).expect("valid rule number");
        assert_eq!(parsed.to_string(), spec);

        let json = serde_json::to_string(&parsed).expect("serialize RuleNumber");
        let round_tripped: RuleNumber =
            serde_json::from_str(&json).expect("deserialize RuleNumber");
        assert_eq!(round_tripped, parsed);
    }

    let entry = cr
        .get_rule(RuleNumber::letter(702, 1, 'a'))
        .expect("702.1a must exist");
    let json = serde_json::to_string(entry).expect("serialize RuleEntry");
    let round_tripped: RuleEntry = serde_json::from_str(&json).expect("deserialize RuleEntry");
    assert_eq!(&round_tripped, entry);
}

#[test]
fn rejects_invalid_rule_numbers_and_inputs() {
    for bad in [
        "", "99", "1000", "601.", "601.abc", "601.2.3", "601.2A", "601a", "704.5aa",
    ] {
        assert!(
            matches!(
                RuleNumber::from_str(bad),
                Err(CrError::InvalidRuleNumber { .. })
            ),
            "expected InvalidRuleNumber for `{bad}`"
        );
    }

    assert_eq!(
        ComprehensiveRules::parse("   \r\n "),
        Err(CrError::EmptyInput)
    );
    assert_eq!(
        ComprehensiveRules::parse("No effective date header here."),
        Err(CrError::MissingEffectiveDate)
    );

    let duplicate = "\u{feff}These rules are effective as of November 6, 2026.\r\n\
                     1. Game Concepts\r\n\
                     100. General\r\n\
                     100.1. First.\r\n\
                     100.1. Duplicate.\r\n";
    assert!(matches!(
        ComprehensiveRules::parse(duplicate),
        Err(CrError::DuplicateRule { .. })
    ));
}
