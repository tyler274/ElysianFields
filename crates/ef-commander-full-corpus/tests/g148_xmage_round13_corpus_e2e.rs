//! G148.73 clean-room E2E audit verifying Round-13 conformance catalog wiring
//! (450 added staples) and strict bucket invariants across `ef-xmage-log-oracle`.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::{ConformanceBucket, default_known_card_names, scan_java_sources};

#[test]
fn round13_catalog_recognizes_450_new_staples_and_preserves_strict_gates() {
    let known = default_known_card_names();
    assert!(
        known.len() >= 2640,
        "expected >= 2640 known cards, got {}",
        known.len()
    );

    let java = r#"
package org.mage.test.synthetic;

public class Round13CorpusAuditTest extends CardTestPlayerBase {
    @Test
    public void testRound13KnownCardsPass() {
        addCard(Zone.BATTLEFIELD, playerA, "Garza's Assassin", 1);
        addCard(Zone.HAND, playerA, "Two-Handed Axe", 1);
        addCard(Zone.BATTLEFIELD, playerA, "High Market", 1);
        addCard(Zone.HAND, playerA, "Hordeling Outburst", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Hollow Marauder", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    }

    @Test
    public void testUnknownCardStillFlagsMissingCard() {
        addCard(Zone.HAND, playerA, "Imaginary Round Thirteen Card", 1);
        execute();
    }

    @Test
    public void testJunitStillFlagsDslUnsupported() {
        addCard(Zone.BATTLEFIELD, playerA, "High Market", 1);
        assertNull(playerA);
        execute();
    }
}
"#;
    let report = scan_java_sources(
        &[(
            "synthetic/Round13CorpusAuditTest.java".to_owned(),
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
        Some(1)
    );
    assert_eq!(
        report
            .bucket_counts
            .get(ConformanceBucket::DslUnsupported.as_str())
            .copied(),
        Some(1)
    );
    assert_eq!(report.top_missing_cards.len(), 1);
    assert_eq!(
        report.top_missing_cards[0].name,
        "Imaginary Round Thirteen Card"
    );
}
