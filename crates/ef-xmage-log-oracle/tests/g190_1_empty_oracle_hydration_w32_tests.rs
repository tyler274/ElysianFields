//! Clean-room integration tests for Wave G190.1 empty-oracle staple hydration.
//!
//! Verifies that hydrating 950 additional existing empty-oracle entries in
//! `staple_card_specs.rs` preserves exact catalog uniqueness (6,317 unique
//! staples, zero duplicates, `heliod, sun-crowned` absent, `"jace beleren"`
//! untouched at `""`) and resolves real rules-engine effects on live `GameState`.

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
        hydrated_count >= 4_600,
        "expected >= 4,600 hydrated staples, got {hydrated_count}"
    );
    assert!(!seen.contains("heliod, sun-crowned"));
    assert!(
        jace_empty,
        "jace beleren must stay empty to preserve existing g160 loyalty test"
    );
}

#[test]
fn hydrated_demolish_destroys_target_artifact_live() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        addCard(Zone.HAND, playerA, "Demolish");
        addCard(Zone.BATTLEFIELD, playerB, "Sol Ring");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Demolish", "Sol Ring");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Sol Ring", 0);
        assertGraveyardCount(playerB, "Sol Ring", 1);
    "#;
    let res = execute_single_java_test(
        "HydratedDemolishTest.java",
        "testDemolishDestroysArtifact",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn hydrated_storms_wrath_clears_small_creatures_live() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        addCard(Zone.HAND, playerA, "Storm's Wrath");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Storm's Wrath");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertPermanentCount(playerB, "Hill Giant", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertGraveyardCount(playerB, "Hill Giant", 1);
    "#;
    let res = execute_single_java_test(
        "HydratedStormsWrathTest.java",
        "testStormsWrathDealsFourToEachCreature",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn hydrated_angelic_purge_exiles_target_permanent_live() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 3);
        addCard(Zone.HAND, playerA, "Angelic Purge");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Angelic Purge", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertExileCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "HydratedAngelicPurgeTest.java",
        "testAngelicPurgeExilesCreature",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn hydrated_cards_fail_honestly_on_wrong_expected_state() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        addCard(Zone.HAND, playerA, "Demolish");
        addCard(Zone.BATTLEFIELD, playerB, "Sol Ring");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Demolish", "Sol Ring");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Sol Ring", 1);
    "#;
    let res = execute_single_java_test(
        "HydratedMismatchW32Test.java",
        "testWrongPermanentCountFailsHonestly",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}

#[test]
fn hydrated_wave32_spot_checks_are_clean_and_non_empty() {
    let names = [
        "clone",
        "isochron scepter",
        "meddling mage",
        "omniscience",
        "hangarback walker",
        "steel overseer",
        "eternal witness",
        "baral, chief of compliance",
        "goblin electromancer",
        "demolish",
        "flicker",
        "storm's wrath",
        "angelic purge",
        "alchemax slayer bots",
        "alchemists retrieval",
    ];
    for target in names {
        let spec = HYDRATED_CORPUS_CARDS
            .iter()
            .find(|s| s.name == target)
            .unwrap_or_else(|| panic!("missing staple {target}"));
        assert!(!spec.oracle_text.is_empty(), "expected non-empty {target}");
        assert!(spec.oracle_text.is_ascii(), "non-ASCII on {target}");
        assert!(!spec.oracle_text.contains('\u{2014}'));
    }
}
