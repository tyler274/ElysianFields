//! Wave G200.1 integration tests verifying end-to-end wiring of reusable
//! `xmage_dsl` helpers (`expand_bounded_for_loops`, `parse_int_const_decl`,
//! `parse_permanent_lookup_decl`, and `lower_assert_equals_expr`) inside
//! `live_batch_executor`.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn single_line_multi_statement_for_loop_expands_and_executes() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Lightning Bolt", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        skipInitShuffling();
        for (int i = 0; i < 2; i++) { castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB); waitStackResolved(1, PhaseStep.PRECOMBAT_MAIN); }
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 14);
    "#;
    let res = execute_single_java_test(
        "Wave200ForWiringTest.java",
        "testSingleLineMultiStmtFor",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn stepped_for_loop_and_long_const_execute_cleanly() {
    let body = r#"
        final long TARGET_LIFE = 14;
        addCard(Zone.HAND, playerA, "Lightning Bolt", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        skipInitShuffling();
        for (int i = 1; i < 5; i += 2) {
            castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        }
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, TARGET_LIFE);
    "#;
    let res = execute_single_java_test(
        "Wave200ForStepTest.java",
        "testSteppedForAndLongConst",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn dsl_assert_equals_getters_lower_and_verify_against_live_state() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.LIBRARY, playerA, "Mountain", 2);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals("life", 17, playerB.getLife());
        Assert.assertEquals("hand", 0, playerA.getHand().count(currentGame));
        Assert.assertEquals("gy", 1, playerA.getGraveyard().count(currentGame));
        Assert.assertEquals("exile", 0, currentGame.getExile().getAllCards(currentGame).size());
    "#;
    let res = execute_single_java_test(
        "Wave200AssertEqualsTest.java",
        "testDslAssertEqualsGetters",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn dsl_assert_equals_honestly_mismatches_wrong_count() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals("wrong gy", 2, playerA.getGraveyard().count(currentGame));
    "#;
    let res = execute_single_java_test(
        "Wave200AssertEqualsMismatchTest.java",
        "testDslAssertEqualsHonestMismatch",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
