//! Wave G177.1 integration tests for `assertWonTheGame`, `Permanent var = getPermanent(...)`
//! local variable bindings (P/T, subtype, tapped, counters, null/notNull), and expanded
//! assertion-only `runCode` lambdas (player/game state bools, stat checks, energy/rad counters).

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn assert_won_the_game_tracks_last_active_player() {
    let body = r#"
        concede(1, PhaseStep.PRECOMBAT_MAIN, playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLostTheGame(playerB);
        assertWonTheGame(playerA);
    "#;
    let res = execute_single_java_test(
        "Wave177WinTest.java",
        "testAssertWonTheGame",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn get_permanent_binding_supports_pt_subtype_tapped_and_notnull() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Permanent lion = getPermanent("Silvercoat Lion", playerA);
        Assert.assertNotNull("lion exists", lion);
        Assert.assertEquals("power", 2, lion.getPower().getValue());
        Assert.assertEquals("toughness", 2, lion.getToughness().getValue());
        Assert.assertTrue("is cat", lion.hasSubtype(SubType.CAT, currentGame));
        Assert.assertFalse("untapped", lion.isTapped());
    "#;
    let res = execute_single_java_test(
        "Wave177GetPermTest.java",
        "testGetPermanentBinding",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn safe_assertion_only_run_code_lambdas_execute() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        concede(1, PhaseStep.PRECOMBAT_MAIN, playerB);
        runCode("verify winner", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, (info, player, game) -> {
            Assert.assertTrue("b lost", playerB.hasLost());
            Assert.assertTrue("ended", currentGame.hasEnded());
            Assert.assertEquals(20, playerA.getLife());
        });
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave177RunCodeTest.java",
        "testSafeRunCodeAsserts",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn assert_won_the_game_catches_real_mismatch_honestly() {
    let body = r#"
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertWonTheGame(playerA);
    "#;
    let res = execute_single_java_test(
        "Wave177WinMismatchTest.java",
        "testWonMismatchHonest",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}
