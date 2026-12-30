//! Integration tests for Wave G164.1 live batch executor upgrades:
//! multi-zone target resolution (Stack/Graveyard/Exile), cast-mode suffix
//! stripping (`using mutate` / `using flashback`), `assertNotType`,
//! `rollbackTurns`, and `{T}: {this} deals` oracle-derived ping damage.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn multizone_target_allows_graveyard_reanimation_and_rejects_missing() {
    let body_gy = r#"
        addCard(Zone.GRAVEYARD, playerA, "Grizzly Bears", 1);
        addCard(Zone.HAND, playerA, "Zombify", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Zombify", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
    "#;
    let res_gy = execute_single_java_test(
        "ReanimateTest.java",
        "testZombifyGraveyardTarget",
        "CardTestPlayerBase",
        body_gy,
    );
    assert_eq!(res_gy.bucket, LiveExecBucket::Pass, "got: {res_gy:?}");

    let body_missing = r#"
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", "Phantom Target");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 20);
    "#;
    let res_missing = execute_single_java_test(
        "MissingTargetTest.java",
        "testRejectMissingTarget",
        "CardTestPlayerBase",
        body_missing,
    );
    assert_eq!(res_missing.bucket, LiveExecBucket::UnsupportedCall);
    assert_eq!(res_missing.primary_reason, "missing_target:phantom target");
}

#[test]
fn cast_mode_suffix_handles_mutate_and_flashback_exile() {
    let body_mut = r#"
        addCard(Zone.HAND, playerA, "Sea-Dasher Octopus", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sea-Dasher Octopus using mutate");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Sea-Dasher Octopus", 1);
    "#;
    let res_mut = execute_single_java_test(
        "MutateTest.java",
        "testSeaDasherMutateSuffix",
        "CardTestPlayerBase",
        body_mut,
    );
    assert_eq!(res_mut.bucket, LiveExecBucket::Pass, "got: {res_mut:?}");

    let body_fb = r#"
        addCard(Zone.GRAVEYARD, playerA, "Think Twice", 1);
        addCard(Zone.LIBRARY, playerA, "Island", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Think Twice using flashback");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertExileCount(playerA, "Think Twice", 1);
    "#;
    let res_fb = execute_single_java_test(
        "FlashbackSuffixTest.java",
        "testThinkTwiceUsingFlashback",
        "CardTestPlayerBase",
        body_fb,
    );
    assert_eq!(res_fb.bucket, LiveExecBucket::Pass, "got: {res_fb:?}");
}

#[test]
fn assert_not_type_and_oracle_ping_and_rollback_turns() {
    let body_not_type = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        assertNotType(playerA, "Grizzly Bears", CardType.ARTIFACT);
        assertNotType("Grizzly Bears", CardType.ENCHANTMENT);
    "#;
    let res_nt = execute_single_java_test(
        "AssertNotTypeTest.java",
        "testAssertNotType",
        "CardTestPlayerBase",
        body_not_type,
    );
    assert_eq!(res_nt.bucket, LiveExecBucket::Pass, "got: {res_nt:?}");

    let body_ping = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Prodigal Pyromancer", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Silvercoat Lion", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: {this} deals", "Silvercoat Lion");
        assertDamageReceived(playerB, "Silvercoat Lion", 1);
    "#;
    let res_ping = execute_single_java_test(
        "PingTest.java",
        "testOracleDerivedPingDamage",
        "CardTestPlayerBase",
        body_ping,
    );
    assert_eq!(res_ping.bucket, LiveExecBucket::Pass, "got: {res_ping:?}");

    let body_rb = r#"
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        rollbackTurns(2, PhaseStep.PRECOMBAT_MAIN, playerA, 1);
        assertLife(playerB, 20);
    "#;
    let res_rb = execute_single_java_test(
        "RollbackTest.java",
        "testRollbackOneTurn",
        "CardTestPlayerBase",
        body_rb,
    );
    assert_eq!(res_rb.bucket, LiveExecBucket::Pass, "got: {res_rb:?}");
}
