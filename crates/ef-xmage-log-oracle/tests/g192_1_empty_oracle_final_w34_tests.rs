//! Clean-room integration tests for Wave G192.1 final empty-oracle hydration.
//!
//! Verifies that hydrating the remaining 457 hydrable empty-oracle entries in
//! `staple_card_specs.rs` lifts coverage to >= 6,000 / 6,317 (95.2%) while
//! preserving exact catalog uniqueness, pure ASCII, zero em dashes, absent
//! `heliod, sun-crowned` sentinel, and untouched empty `"jace beleren"`.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn staple_catalog_reaches_six_thousand_hydrated_with_invariants() {
    assert_eq!(HYDRATED_CORPUS_CARDS.len(), 6_317);
    let mut seen = BTreeSet::new();
    let mut hydrated = 0usize;
    let mut empty = 0usize;
    let mut jace_empty = false;
    for spec in HYDRATED_CORPUS_CARDS {
        assert!(spec.oracle_text.is_ascii(), "non-ASCII on {}", spec.name);
        assert!(
            !spec.oracle_text.contains('\u{2014}'),
            "em dash on {}",
            spec.name
        );
        assert!(seen.insert(spec.name), "duplicate entry: {}", spec.name);
        if spec.oracle_text.is_empty() {
            empty += 1;
        } else {
            hydrated += 1;
        }
        if spec.name == "jace beleren" {
            jace_empty = spec.oracle_text.is_empty();
        }
    }
    assert!(
        hydrated >= 6_000,
        "expected >= 6,000 hydrated staples, got {hydrated}"
    );
    assert!(
        empty <= 310,
        "expected <= 310 remaining empty staples, got {empty}"
    );
    assert!(!seen.contains("heliod, sun-crowned"));
    assert!(
        jace_empty,
        "jace beleren must stay empty to preserve existing g160 loyalty test"
    );
}

#[test]
fn hydrated_auramancer_and_spot_checks_are_clean() {
    let names = [
        "auramancer",
        "doubling season",
        "panharmonicon",
        "sakashima the impostor",
        "phantasmal image",
        "stonebinder's familiar",
        "deadbridge goliath",
        "norin the wary",
        "necromancy",
        "lunarch veteran",
        "delver of secrets",
        "tavern ruffian",
        "jace, vryn's prodigy",
        "valki, god of lies",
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

#[test]
fn hydrated_vanilla_entries_stay_empty() {
    for vanilla in ["grizzly bears", "silvercoat lion", "memnite"] {
        let spec = HYDRATED_CORPUS_CARDS
            .iter()
            .find(|s| s.name == vanilla)
            .unwrap_or_else(|| panic!("missing staple {vanilla}"));
        assert!(
            spec.oracle_text.is_empty(),
            "vanilla creature {vanilla} must stay empty, got {:?}",
            spec.oracle_text
        );
    }
}

#[test]
fn hydrated_curious_pair_food_and_auramancer_mismatch_behave_honestly() {
    let cp_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Curious Pair");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Curious Pair");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Curious Pair", 1);
    "#;
    let cp_res = execute_single_java_test(
        "HydratedCuriousPairTest.java",
        "testCuriousPairResolves",
        "CardTestPlayerBase",
        cp_body,
    );
    assert_eq!(cp_res.bucket, LiveExecBucket::Pass, "got {cp_res:?}");

    let bad_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Curious Pair");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Curious Pair");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Curious Pair", 2);
    "#;
    let bad_res = execute_single_java_test(
        "HydratedCuriousPairMismatchTest.java",
        "testWrongCountFailsHonestly",
        "CardTestPlayerBase",
        bad_body,
    );
    assert_eq!(
        bad_res.bucket,
        LiveExecBucket::EngineMismatch,
        "got {bad_res:?}"
    );
}
