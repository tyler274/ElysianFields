//! Wave G182.3 integration tests for genuine `ENERGY`, `RAD`, and `EXPERIENCE`
//! player counter tracking (including `Greenbelt Rampager` pay-or-bounce ETB),
//! fail-closed handling of unmodeled player counters, Wave 24 staples/tokens,
//! unhydrated sentinel hygiene, and honest mismatch reporting.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn greenbelt_rampager_bounces_for_energy_then_stays_and_spends_two() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 3);
        addCard(Zone.HAND, playerA, "Greenbelt Rampager");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Greenbelt Rampager");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Greenbelt Rampager");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Greenbelt Rampager");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Greenbelt Rampager", 1);
        assertHandCount(playerA, "Greenbelt Rampager", 0);
        assertCounterCount(playerA, CounterType.ENERGY, 0);
    "#;
    let res = execute_single_java_test(
        "Wave182GreenbeltFullTest.java",
        "testGreenbeltThreeCasts",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");

    let first_only = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 1);
        addCard(Zone.HAND, playerA, "Greenbelt Rampager");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Greenbelt Rampager");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Greenbelt Rampager", 0);
        assertHandCount(playerA, "Greenbelt Rampager", 1);
        assertCounterCount(playerA, CounterType.ENERGY, 1);
    "#;
    let res1 = execute_single_java_test(
        "Wave182GreenbeltFirstTest.java",
        "testGreenbeltFirstCast",
        "CardTestPlayerBase",
        first_only,
    );
    assert_eq!(res1.bucket, LiveExecBucket::Pass, "got {res1:?}");
}

#[test]
fn amped_raptor_and_primal_prayers_grant_energy_counters() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 4);
        addCard(Zone.HAND, playerA, "Amped Raptor");
        addCard(Zone.HAND, playerA, "Primal Prayers");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Amped Raptor");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Primal Prayers");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, CounterType.ENERGY, 4);
    "#;
    let res = execute_single_java_test(
        "Wave182EnergyGainTest.java",
        "testEnergyGainStacks",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn rad_and_experience_counters_report_exact_zero_and_honest_mismatch() {
    let ok_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, CounterType.RAD, 0);
        assertCounterCount(playerA, CounterType.EXPERIENCE, 0);
    "#;
    let ok = execute_single_java_test(
        "Wave182RadExpOkTest.java",
        "testRadExpZero",
        "CardTestPlayerBase",
        ok_body,
    );
    assert_eq!(ok.bucket, LiveExecBucket::Pass, "got {ok:?}");

    let mm_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, CounterType.RAD, 1);
    "#;
    let mm = execute_single_java_test(
        "Wave182RadMismatchTest.java",
        "testRadMismatchHonest",
        "CardTestPlayerBase",
        mm_body,
    );
    assert_eq!(mm.bucket, LiveExecBucket::EngineMismatch, "got {mm:?}");
}

#[test]
fn unknown_player_counter_remains_unsupported() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, CounterType.TICKET, 1);
    "#;
    let res = execute_single_java_test(
        "Wave182UnknownCounterTest.java",
        "testTicketCounterUnsupported",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::UnsupportedCall, "got {res:?}");
    assert_eq!(res.primary_reason, "unmodeled_player_counter:TICKET");
}

#[test]
fn wave24_staples_tokens_and_unhydrated_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Army Token");
        addCard(Zone.BATTLEFIELD, playerA, "Human Token");
        addCard(Zone.BATTLEFIELD, playerA, "Dinosaur Token");
        addCard(Zone.BATTLEFIELD, playerA, "Phyrexian Germ Token");
        addCard(Zone.BATTLEFIELD, playerA, "Myr Token");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.HAND, playerA, "Volcanic Hammer");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Volcanic Hammer", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Goblin Army Token", 0);
        assertPowerToughness(playerA, "Human Token", 1, 1);
        assertPowerToughness(playerA, "Dinosaur Token", 3, 3);
        assertAbility(playerA, "Dinosaur Token", TrampleAbility.getInstance(), true);
        assertPermanentCount(playerA, "Phyrexian Germ Token", 0);
        assertPowerToughness(playerA, "Myr Token", 1, 1);
        assertLife(playerB, 17);
    "#;
    let res = execute_single_java_test(
        "Wave182StaplesTest.java",
        "testWave24StaplesAndTokens",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");

    let hydration = build_oracle_hydration_map(&[]);
    assert!(
        !hydration.contains_key("heliod, sun-crowned"),
        "sentinel card must remain unhydrated"
    );
}
