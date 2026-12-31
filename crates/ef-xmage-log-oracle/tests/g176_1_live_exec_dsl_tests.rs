//! Wave G176.1 integration tests for `Assert.assertEquals`, `Assert.assertTrue`,
//! `Assert.assertFalse`, bounded `for` loop unrolling (inline & countdown & nested),
//! and `playerX.getLibrary().clear()`.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn assert_true_false_player_and_game_state_queries() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        concede(1, PhaseStep.PRECOMBAT_MAIN, playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertTrue("playerB lost", playerB.hasLost());
        Assert.assertFalse("playerB out", playerB.isInGame());
        Assert.assertTrue("playerA alive", playerA.isInGame());
        Assert.assertTrue("game ended", currentGame.hasEnded());
        Assert.assertFalse("not a draw", currentGame.isADraw());
    "#;
    let res = execute_single_java_test(
        "Wave176StateBoolTest.java",
        "testPlayerAndGameStateBools",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn assert_equals_pure_helpers_and_stat_comparisons() {
    let body = r#"
        addCard(Zone.LIBRARY, playerA, "Forest", 3);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals("UG", getColorIdentityString("Simic Signet"));
        Assert.assertEquals("{2}{G}", ManaUtil.condenseManaCostString("{1}{1}{G}"));
        Assert.assertEquals(42, CardUtil.parseCardNumberAsInt("42a"));
        Assert.assertTrue(CardUtil.haveSameNames("Armed // Dangerous", "Armed"));
        Assert.assertFalse(CardUtil.haveSameNames("", ""));
        Assert.assertEquals(playerA.getLife(), 20);
        Assert.assertTrue(playerA.getLibrary().size() >= 2);
    "#;
    let res = execute_single_java_test(
        "Wave176PureHelpersTest.java",
        "testAssertEqualsPureHelpers",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn clear_library_and_inline_countdown_for_loops() {
    let body = r#"
        addCard(Zone.LIBRARY, playerA, "Plains", 5);
        playerA.getLibrary().clear();
        for (int i = 0; i < 3; i++) { addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1); }
        for (int j = 2; j >= 1; j--) {
            addCard(Zone.LIBRARY, playerA, "Mountain", 1);
        }
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals(2, playerA.getLibrary().size());
        assertPermanentCount(playerA, "Grizzly Bears", 3);
    "#;
    let res = execute_single_java_test(
        "Wave176LoopsAndLibraryTest.java",
        "testClearLibraryAndLoops",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn assert_equals_catches_real_mismatch_honestly() {
    let body = r#"
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertTrue(playerB.hasLost());
    "#;
    let res = execute_single_java_test(
        "Wave176MismatchTest.java",
        "testHonestMismatch",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}
