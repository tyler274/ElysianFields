//! Integration tests for Wave G165.1 live batch executor upgrades:
//! Planeswalker loyalty activations (`+N:`, `-N:`, CR 704.5i 0-loyalty SBA,
//! honest insufficient-loyalty reject), standard/Ikoria keyword and named
//! counters (granting matching keywords), `target_destroy`, and 7-arg
//! `checkPermanentCount`.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn planeswalker_loyalty_plus_minus_sba_and_unaffordable_reject() {
    let body_ok = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Jace Beleren", 1);
        addCounters(1, PhaseStep.UPKEEP, playerA, "Jace Beleren", CounterType.LOYALTY, 3);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "+1:");
        assertCounterCount(playerA, "Jace Beleren", CounterType.LOYALTY, 4);
        activateAbility(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "-4:");
        assertPermanentCount(playerA, "Jace Beleren", 0);
        assertGraveyardCount(playerA, "Jace Beleren", 1);
    "#;
    let res_ok = execute_single_java_test(
        "LoyaltyTest.java",
        "testLoyaltyPlusMinusAndZeroSba",
        "CardTestPlayerBase",
        body_ok,
    );
    assert_eq!(res_ok.bucket, LiveExecBucket::Pass, "got: {res_ok:?}");

    let body_unaff = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Jace Beleren", 1);
        addCounters(1, PhaseStep.UPKEEP, playerA, "Jace Beleren", CounterType.LOYALTY, 2);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "-5:");
        assertCounterCount(playerA, "Jace Beleren", CounterType.LOYALTY, 2);
    "#;
    let res_unaff = execute_single_java_test(
        "LoyaltyTest.java",
        "testLoyaltyRejectUnaffordable",
        "CardTestPlayerBase",
        body_unaff,
    );
    assert_eq!(res_unaff.bucket, LiveExecBucket::UnsupportedCall);
    assert_eq!(res_unaff.primary_reason, "insufficient_loyalty");
}

#[test]
fn keyword_and_named_counters_track_counts_and_grant_keywords() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.FLYING, 1);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.SHIELD, 2);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.INDESTRUCTIBLE, 1);
        assertCounterCount(playerA, "Grizzly Bears", CounterType.FLYING, 1);
        assertCounterCount(playerA, "Grizzly Bears", CounterType.SHIELD, 2);
        assertAbility(playerA, "Grizzly Bears", FlyingAbility.getInstance(), true);
        assertAbility(playerA, "Grizzly Bears", IndestructibleAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "KeywordCountersTest.java",
        "testFlyingShieldIndestructibleCounters",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn target_destroy_and_seven_arg_check_permanent_count() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "target destroy", "Grizzly Bears");
        checkPermanentCount("after destroy", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "TargetDestroyTest.java",
        "testTargetDestroyAndCheckPerm7",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}
