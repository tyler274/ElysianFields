//! G148.66 clean-room E2E tests verifying Round-11 conformance catalog wiring,
//! ` with ` casting-mode suffix precision (preserving real card names like
//! `"One with Nothing"`, `"Craft with Pride"`, `"Grapple with the Past"`), and
//! non-card keyword filtering (`"Fore"`, `"Suspend"`, `"untap all"`, `"tap all"`).

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::{ConformanceBucket, default_known_card_names, scan_java_sources};

#[test]
fn round11_catalog_preserves_with_card_names_and_filters_keyword_abbrevs() {
    let java = r#"
package org.mage.test.synthetic;

public class Round11PrecisionTest extends CardTestPlayerBase {
    @Test
    public void testKnownWithNamesAndKeywordAbbrevsPass() {
        addCard(Zone.HAND, playerA, "One with Nothing", 1);
        addCard(Zone.HAND, playerA, "Craft with Pride", 1);
        addCard(Zone.HAND, playerA, "Grapple with the Past", 1);
        addCard(Zone.HAND, playerA, "Vengeful Strangler", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Silent Arbiter", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Fore");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Suspend");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "untap all");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "tap all");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testUnknownWithNameIsNotTruncatedToFirstWord() {
        addCard(Zone.BATTLEFIELD, playerA, "One with the Fictional Stars", 1);
        execute();
    }

    @Test
    public void testModeSuffixStillStrippedForMissingCheck() {
        addCard(Zone.HAND, playerA, "Synthetic Wave with overload", 1);
        execute();
    }
}
"#;
    let known = default_known_card_names();
    let report = scan_java_sources(
        &[(
            "synthetic/Round11PrecisionTest.java".to_owned(),
            java.to_owned(),
        )],
        &known,
    );
    assert_eq!(report.total_tests_classified, 3);
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::Pass.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::MissingCard.as_str())
            .copied(),
        Some(2)
    );
    let missing_names: Vec<&str> = report
        .top_missing_cards
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert!(
        missing_names.contains(&"One with the Fictional Stars"),
        "expected full name preserved, got {missing_names:?}"
    );
    assert!(
        missing_names.contains(&"Synthetic Wave"),
        "expected overload suffix stripped, got {missing_names:?}"
    );
    assert!(
        !missing_names.contains(&"One"),
        "regression: truncated 'One' appeared in {missing_names:?}"
    );
    for kw in ["Fore", "Suspend", "untap all", "tap all"] {
        assert!(
            !missing_names.contains(&kw),
            "keyword `{kw}` leaked into missing cards: {missing_names:?}"
        );
    }
}
