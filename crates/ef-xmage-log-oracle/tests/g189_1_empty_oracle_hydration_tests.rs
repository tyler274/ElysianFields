//! Clean-room integration tests for empty-oracle staple spec hydration.
//!
//! Verifies that newly hydrated pure-ASCII oracle text on existing entries in
//! `staple_card_specs.rs` preserves exact catalog uniqueness (6,317 unique
//! staples, zero duplicates, `heliod, sun-crowned` absent) and lights up live
//! rules-engine execution without any per-test shortcuts or greenwashing.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};
use ef_xmage_log_oracle::staple_card_specs::HYDRATED_CORPUS_CARDS;

#[test]
fn staple_catalog_preserves_exact_count_uniqueness_and_sentinel() {
    assert_eq!(
        HYDRATED_CORPUS_CARDS.len(),
        6_317,
        "hydration must only populate existing entries"
    );
    let mut seen = BTreeSet::new();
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
    }
    assert!(
        !seen.contains("heliod, sun-crowned"),
        "unhydrated sentinel must remain absent"
    );
}

#[test]
fn hydrated_planeswalker_and_enters_counter_creature_resolve_live() {
    let pw_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Vraska the Unseen");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Vraska the Unseen");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Vraska the Unseen", 1);
        assertCounterCount(playerA, "Vraska the Unseen", CounterType.LOYALTY, 5);
    "#;
    let pw_res = execute_single_java_test(
        "HydratedPlaneswalkerTest.java",
        "testVraskaStartingLoyalty",
        "CardTestPlayerBase",
        pw_body,
    );
    assert_eq!(pw_res.bucket, LiveExecBucket::Pass, "got {pw_res:?}");

    let ctr_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.HAND, playerA, "Chainbreaker");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Chainbreaker");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Chainbreaker", 1);
        assertCounterCount(playerA, "Chainbreaker", CounterType.M1M1, 2);
    "#;
    let ctr_res = execute_single_java_test(
        "HydratedChainbreakerTest.java",
        "testChainbreakerEntersWithMinusCounters",
        "CardTestPlayerBase",
        ctr_body,
    );
    assert_eq!(ctr_res.bucket, LiveExecBucket::Pass, "got {ctr_res:?}");
}

#[test]
fn hydrated_token_and_burn_spells_resolve_live() {
    let token_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        addCard(Zone.HAND, playerA, "Captain's Call");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Captain's Call");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Soldier Token", 3);
    "#;
    let token_res = execute_single_java_test(
        "HydratedTokenSpellTest.java",
        "testCaptainsCallCreatesThreeSoldiers",
        "CardTestPlayerBase",
        token_body,
    );
    assert_eq!(token_res.bucket, LiveExecBucket::Pass, "got {token_res:?}");

    let burn_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.HAND, playerA, "No Admittance");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "No Admittance", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 17);
    "#;
    let burn_res = execute_single_java_test(
        "HydratedBurnSpellTest.java",
        "testNoAdmittanceDealsThreeDamage",
        "CardTestPlayerBase",
        burn_body,
    );
    assert_eq!(burn_res.bucket, LiveExecBucket::Pass, "got {burn_res:?}");
}

#[test]
fn hydrated_exile_and_sweeper_spells_resolve_live() {
    let exile_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 2);
        addCard(Zone.HAND, playerA, "Deliver from Chaos");
        addCard(Zone.BATTLEFIELD, playerB, "Sol Ring");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Deliver from Chaos", "Sol Ring");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Sol Ring", 0);
        assertExileCount(playerB, "Sol Ring", 1);
    "#;
    let exile_res = execute_single_java_test(
        "HydratedExileSpellTest.java",
        "testDeliverFromChaosExilesArtifact",
        "CardTestPlayerBase",
        exile_body,
    );
    assert_eq!(exile_res.bucket, LiveExecBucket::Pass, "got {exile_res:?}");

    let sweep_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.HAND, playerA, "Yamabushi's Storm");
        addCard(Zone.BATTLEFIELD, playerB, "Elite Vanguard");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Yamabushi's Storm");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Elite Vanguard", 0);
        assertGraveyardCount(playerB, "Elite Vanguard", 1);
    "#;
    let sweep_res = execute_single_java_test(
        "HydratedSweepSpellTest.java",
        "testYamabushisStormKillsOneToughness",
        "CardTestPlayerBase",
        sweep_body,
    );
    assert_eq!(sweep_res.bucket, LiveExecBucket::Pass, "got {sweep_res:?}");
}

#[test]
fn hydrated_cards_fail_honestly_on_wrong_expected_state() {
    let wrong_loy = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Vraska the Unseen");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Vraska the Unseen");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Vraska the Unseen", CounterType.LOYALTY, 3);
    "#;
    let res = execute_single_java_test(
        "HydratedMismatchTest.java",
        "testWrongLoyaltyFailsHonestly",
        "CardTestPlayerBase",
        wrong_loy,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}

#[test]
fn hydrated_draw_discard_and_non_empty_spot_checks() {
    let hydrated_names = [
        "vraska the unseen",
        "chainbreaker",
        "dark depths",
        "captain's call",
        "no admittance",
        "deliver from chaos",
        "yamabushi's storm",
        "disdainful stroke",
        "focus the mind",
        "withstand death",
        "anaba shaman",
        "glittermonger",
        "archivist",
    ];
    for target in hydrated_names {
        let found = HYDRATED_CORPUS_CARDS
            .iter()
            .find(|s| s.name == target)
            .unwrap_or_else(|| panic!("missing staple {target}"));
        assert!(
            !found.oracle_text.is_empty(),
            "expected hydrated oracle text on {target}"
        );
    }
}
