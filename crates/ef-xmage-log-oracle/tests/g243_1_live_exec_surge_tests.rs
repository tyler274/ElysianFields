//! Wave G243.1 integration tests verifying wiring of G238.1 DSL helpers
//! (`lower_assert_false_expr`, `parse_string_const_decl`), `assertHasNotWonTheGame`,
//! `checkCommandCardCount`, and all `TraceAssertion` variants in `live_batch_executor`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, execute_single_java_test_with_hydration,
};

fn run_test(name: &str, body: &str) -> ef_xmage_log_oracle::LiveExecTestResult {
    execute_single_java_test_with_hydration(
        "synthetic/G243SurgeTest.java",
        name,
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
}

#[test]
fn g243_assert_has_not_won_and_string_const_and_assert_false_lower() {
    let body = r#"
        final String bear = "Grizzly Bears";
        addCard(Zone.BATTLEFIELD, playerA, bear);
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();
        assertPermanentCount(playerA, bear, 1);
        assertHasNotWonTheGame(playerA);
        assertHasNotWonTheGame(playerB);
        Assert.assertFalse(playerA.getLife() != 20);
    "#;
    let res = run_test("G243SurgeTest::hasNotWonAndStringConst", body);
    assert_eq!(
        res.bucket,
        LiveExecBucket::Pass,
        "expected Pass, got {:?} ({})",
        res.bucket,
        res.primary_reason
    );
}

#[test]
fn g243_assert_has_not_won_fails_honestly_when_opponent_lost() {
    let body = r#"
        setLife(playerB, 0);
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();
        assertHasNotWonTheGame(playerA);
    "#;
    let res = run_test("G243SurgeTest::hasNotWonDetectsWin", body);
    assert_eq!(
        res.bucket,
        LiveExecBucket::EngineMismatch,
        "expected EngineMismatch when playerA won, got {:?} ({})",
        res.bucket,
        res.primary_reason
    );
}

#[test]
fn g243_check_command_card_count_and_run_code_permanent_pt_assertions() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();
        checkCommandCardCount("empty cmd", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 0);
        runCode("check", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            assertPermanentCount(playerA, "Grizzly Bears", 1);
            assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
        });
    "#;
    let res = run_test("G243SurgeTest::commandCountAndRunCode", body);
    assert_eq!(
        res.bucket,
        LiveExecBucket::Pass,
        "expected Pass, got {:?} ({})",
        res.bucket,
        res.primary_reason
    );
}

#[test]
fn g243_check_command_card_count_fails_honestly_on_mismatch() {
    let body = r#"
        setStopAt(1, PhaseStep.PRECOMBAT_MAIN);
        execute();
        checkCommandCardCount("bad cmd count", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 1);
    "#;
    let res = run_test("G243SurgeTest::badCommandCount", body);
    assert_eq!(
        res.bucket,
        LiveExecBucket::EngineMismatch,
        "expected EngineMismatch on wrong command count, got {:?} ({})",
        res.bucket,
        res.primary_reason
    );
}
