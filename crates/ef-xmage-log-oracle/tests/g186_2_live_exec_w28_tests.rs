//! Wave G186.2 integration tests for CR 122.6 enters-with counters (without
//! P/T double-counting), ETB opponent life loss, ETB destroy/exile target
//! creature, multiplayer `each opponent loses` spell resolution, Wave 28
//! staple hydration, unhydrated sentinel hygiene, and honest mismatch output.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn cr_122_6_enters_with_counters_sets_counter_count_without_double_counting_pt() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 3);
        addCard(Zone.HAND, playerA, "Spike Feeder");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Spike Feeder");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Spike Feeder", 1);
        assertCounterCount(playerA, "Spike Feeder", CounterType.P1P1, 2);
        assertPowerToughness(playerA, "Spike Feeder", 2, 2);
    "#;
    let res = execute_single_java_test(
        "Wave186EntersWithCountersTest.java",
        "testSpikeFeederEntersWithTwoCounters",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn cr_122_6_arcbound_worker_enters_with_one_counter() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 1);
        addCard(Zone.HAND, playerA, "Arcbound Worker");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Arcbound Worker");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Arcbound Worker", 1);
        assertCounterCount(playerA, "Arcbound Worker", CounterType.P1P1, 1);
        assertPowerToughness(playerA, "Arcbound Worker", 1, 1);
    "#;
    let res = execute_single_java_test(
        "Wave186ArcboundWorkerTest.java",
        "testArcboundWorkerEntersWithOneCounter",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn cr_122_6_other_creatures_modifier_does_not_grant_self_counter() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grumgully, the Generous");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grumgully, the Generous");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grumgully, the Generous", 1);
        assertCounterCount(playerA, "Grumgully, the Generous", CounterType.P1P1, 0);
    "#;
    let res = execute_single_java_test(
        "Wave186GrumgullySelfCheckTest.java",
        "testGrumgullyDoesNotSelfGrantCounter",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn etb_each_opponent_loses_life_updates_opponent_life() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.HAND, playerA, "Grim Guardian");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grim Guardian");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grim Guardian", 1);
        assertLife(playerA, 20);
        assertLife(playerB, 19);
    "#;
    let res = execute_single_java_test(
        "Wave186EtbLifeLossTest.java",
        "testGrimGuardianEtbDrainsOpponent",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn etb_destroy_target_creature_moves_target_to_graveyard() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 4);
        addCard(Zone.HAND, playerA, "Ravenous Chupacabra");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Ravenous Chupacabra", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Ravenous Chupacabra", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "Wave186EtbDestroyTest.java",
        "testRavenousChupacabraDestroysCreature",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn etb_exile_target_creature_moves_target_to_exile() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.HAND, playerA, "Journey to Nowhere");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Journey to Nowhere", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Journey to Nowhere", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertExileCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "Wave186EtbExileTest.java",
        "testJourneyToNowhereExilesCreature",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave28_cr_122_6_wrong_counter_count_reports_honest_mismatch() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 3);
        addCard(Zone.HAND, playerA, "Spike Feeder");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Spike Feeder");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Spike Feeder", CounterType.P1P1, 5);
    "#;
    let res = execute_single_java_test(
        "Wave186CounterMismatchTest.java",
        "testSpikeFeederWrongCounterCount",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    assert_eq!(res.primary_reason, "assertCounterCount:exp=5:act=2");
}

#[test]
fn wave28_staples_hydrated_and_sentinel_remains_unhydrated() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Spike Feeder");
        addCard(Zone.BATTLEFIELD, playerA, "Arcbound Worker");
        addCard(Zone.BATTLEFIELD, playerA, "Grim Guardian");
        addCard(Zone.BATTLEFIELD, playerA, "Ravenous Chupacabra");
        addCard(Zone.BATTLEFIELD, playerA, "Journey to Nowhere");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Spike Feeder", 1);
        assertPermanentCount(playerA, "Arcbound Worker", 1);
        assertPermanentCount(playerA, "Grim Guardian", 1);
        assertPermanentCount(playerA, "Ravenous Chupacabra", 1);
        assertPermanentCount(playerA, "Journey to Nowhere", 1);
    "#;
    let res = execute_single_java_test(
        "Wave186StaplesTest.java",
        "testWave28Staples",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");

    let map = build_oracle_hydration_map(&[]);
    assert!(
        !map.contains_key("heliod, sun-crowned"),
        "sentinel card must remain unhydrated"
    );
}
