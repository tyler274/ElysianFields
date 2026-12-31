//! Wave G185.2 integration tests for expanded `preprocess_try_catch` exception
//! types (`UnsupportedOperationException`, `IllegalArgumentException`, etc.),
//! safe read-only/assertion `runCode(...)` lambdas (and fail-closed rejection
//! of mutating lambdas), bounded `for` loops, Wave 27 staples, unhydrated
//! sentinel hygiene, and honest mismatch reporting.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn try_catch_unsupported_operation_exception_marks_expected_error() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        try {
            execute();
            fail("Expected exception not thrown");
        } catch (UnsupportedOperationException ue) {
            TestCase.assertEquals("expected", ue.getMessage());
        }
    "#;
    let res = execute_single_java_test(
        "Wave185TryCatchTest.java",
        "testTryCatchUnsupportedOp",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    assert_eq!(res.primary_reason, "expected_error_not_thrown");
}

#[test]
fn safe_run_code_read_only_assertions_execute() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.GRAVEYARD, playerA, "Swamp");
        addCard(Zone.EXILE, playerA, "Forest");
        runCode("verify state", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            assertLife(player, 20);
            assertTapped(player, "Mountain", false);
            assertPermanentCount(player, "Mountain", 1);
            assertHandCount(player, "Lightning Bolt", 1);
            assertGraveyardCount(player, "Swamp", 1);
            assertExileCount(player, "Forest", 1);
        });
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave185RunCodeOkTest.java",
        "testSafeRunCodeAssertions",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn mutating_run_code_remains_strictly_unsupported() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        runCode("mutate", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            game.addObject(new CustomState());
        });
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave185RunCodeMutateTest.java",
        "testMutatingRunCodeRejected",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::UnsupportedCall, "got {res:?}");
    assert_eq!(res.primary_reason, "unsupported_run_code");
}

#[test]
fn safe_run_code_mismatch_reported_honestly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        runCode("bad life", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, player, game) -> {
            assertLife(player, 15);
        });
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave185RunCodeMismatchTest.java",
        "testRunCodeLifeMismatch",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    assert_eq!(res.primary_reason, "assertLife:exp=15:act=20");
}

#[test]
fn bounded_for_loop_unrolls_cleanly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        for (int i = 0; i < 3; i++) {
            activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}");
        }
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTappedCount("Mountain", true, 3);
        Assert.assertEquals(3, playerA.getManaPool().count());
    "#;
    let res = execute_single_java_test(
        "Wave185ForLoopTest.java",
        "testBoundedForLoop",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave27_staples_and_unhydrated_sentinel() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Sleep");
        addCard(Zone.HAND, playerA, "Echoing Decay");
        addCard(Zone.HAND, playerA, "Stock Up");
        addCard(Zone.BATTLEFIELD, playerA, "Riverglide Pathway");
        addCard(Zone.BATTLEFIELD, playerA, "Sejiri Shelter");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, "Sleep", 1);
        assertHandCount(playerA, "Echoing Decay", 1);
        assertHandCount(playerA, "Stock Up", 1);
        assertPermanentCount(playerA, "Riverglide Pathway", 1);
        assertPermanentCount(playerA, "Sejiri Shelter", 1);
    "#;
    let res = execute_single_java_test(
        "Wave185StaplesTest.java",
        "testWave27Staples",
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
