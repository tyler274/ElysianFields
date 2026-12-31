//! Wave G172.1 tests: Animal Sanctuary `{2}, {T}:`, generic Discard activation,
//! Typecycling / Cycling life-gain trigger (CR 702.29e), and Flashback staples.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn animal_sanctuary_boosts_target_creature_with_counter() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Animal Sanctuary", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Birds of Paradise", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}, {T}: ", "Birds of Paradise");
        setStopAt(1, PhaseStep.POSTCOMBAT_MAIN);
        execute();
        assertCounterCount(playerA, "Birds of Paradise", CounterType.P1P1, 1);
    "#;
    let r = execute_single_java_test(
        "AnimalSanctuaryTest.java",
        "boostBird",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn discard_activated_ability_moves_card_to_graveyard() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Wild Mongrel", 1);
        addCard(Zone.HAND, playerA, "Forest", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Discard a card: Wild Mongrel gets +1/+1");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 0);
        assertGraveyardCount(playerA, "Forest", 1);
        assertPowerToughness(playerA, "Wild Mongrel", 3, 3);
    "#;
    let r = execute_single_java_test(
        "WildMongrelTest.java",
        "testDiscardPump",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn renewed_faith_cycling_draws_and_gains_life() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.HAND, playerA, "Renewed Faith", 1);
        addCard(Zone.LIBRARY, playerA, "Plains", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cycling {1}{W}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 1);
        assertGraveyardCount(playerA, "Renewed Faith", 1);
        assertLife(playerA, 22);
    "#;
    let r = execute_single_java_test(
        "RenewedFaithTest.java",
        "testCyclingLifeGain",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn basic_landcycling_discards_and_draws() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Ash Barrens", 1);
        addCard(Zone.HAND, playerA, "Ash Barrens", 1);
        addCard(Zone.LIBRARY, playerA, "Mountain", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Basic landcycling {1}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 1);
        assertGraveyardCount(playerA, "Ash Barrens", 1);
    "#;
    let r = execute_single_java_test(
        "AshBarrensTest.java",
        "testBasicLandcycling",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}
