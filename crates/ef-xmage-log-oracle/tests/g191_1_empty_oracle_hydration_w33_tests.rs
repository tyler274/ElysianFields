//! Clean-room integration tests for Wave G191.1 empty-oracle staple hydration.
//!
//! Verifies that hydrating 950 more existing empty-oracle entries in
//! `staple_card_specs.rs` preserves exact catalog uniqueness (6,317 unique
//! staples, zero duplicates, >= 5,550 hydrated, `heliod, sun-crowned` absent,
//! `"jace beleren"` untouched at `""`) and exercises live `GameState` execution.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn staple_catalog_preserves_count_uniqueness_and_sentinels() {
    assert_eq!(HYDRATED_CORPUS_CARDS.len(), 6_317);
    let mut seen = BTreeSet::new();
    let mut hydrated_count = 0usize;
    let mut jace_empty = false;
    for spec in HYDRATED_CORPUS_CARDS {
        assert!(
            spec.oracle_text.is_ascii(),
            "non-ASCII oracle text on {}",
            spec.name
        );
        assert!(
            !spec.oracle_text.contains('\u{2014}'),
            "em dash in oracle text on {}",
            spec.name
        );
        assert!(
            seen.insert(spec.name),
            "duplicate staple entry: {}",
            spec.name
        );
        if !spec.oracle_text.is_empty() {
            hydrated_count += 1;
        }
        if spec.name == "jace beleren" {
            jace_empty = spec.oracle_text.is_empty();
        }
    }
    assert!(
        hydrated_count >= 5_550,
        "expected >= 5,550 hydrated staples, got {hydrated_count}"
    );
    assert!(!seen.contains("heliod, sun-crowned"));
    assert!(
        jace_empty,
        "jace beleren must stay empty to preserve existing g160 loyalty test"
    );
}

#[test]
fn hydrated_sylvan_ranger_searches_basic_land_to_hand_live() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Sylvan Ranger");
        addCard(Zone.LIBRARY, playerA, "Plains");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sylvan Ranger");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Sylvan Ranger", 1);
        assertHandCount(playerA, "Plains", 1);
    "#;
    let res = execute_single_java_test(
        "HydratedSylvanRangerTest.java",
        "testSylvanRangerFetchesBasicLandToHand",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn hydrated_sylvan_ranger_fails_honestly_on_wrong_hand_count() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Sylvan Ranger");
        addCard(Zone.LIBRARY, playerA, "Plains");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sylvan Ranger");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, "Plains", 0);
    "#;
    let res = execute_single_java_test(
        "HydratedSylvanRangerMismatchTest.java",
        "testWrongFetchedLandCountFailsHonestly",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}

#[test]
fn hydrated_wave33_spot_checks_are_clean_and_non_empty() {
    let names = [
        "sylvan ranger",
        "living twister",
        "young pyromancer",
        "yavimaya elder",
        "thalia's lieutenant",
        "heartfire hero",
        "soulherder",
        "kambal, profiteering mayor",
        "bloodchief ascension",
        "archmage ascension",
        "survival of the fittest",
        "zendikar resurgent",
        "stasis",
        "gods willing",
    ];
    for target in names {
        let spec = HYDRATED_CORPUS_CARDS
            .iter()
            .find(|s| s.name == target)
            .unwrap_or_else(|| panic!("missing staple {target}"));
        assert!(!spec.oracle_text.is_empty(), "expected non-empty {target}");
        assert!(spec.oracle_text.is_ascii(), "non-ASCII on {target}");
        assert!(!spec.oracle_text.contains("</i>"));
        assert!(!spec.oracle_text.contains("{tap}"));
    }
}
