//! Wave G173.1 tests: `checkMonarch` & Monarch ETB crown/transfer (CR 722),
//! `Wand of the Worldsoul` granting Convoke to the next spell, and `Roon of the
//! Hidden Realm` `{2}` exile activation.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn check_monarch_tracks_etb_crown_and_transfer() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Thorn of the Black Rose", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 4);
        addCard(Zone.HAND, playerD, "Thorn of the Black Rose", 1);
        addCard(Zone.BATTLEFIELD, playerD, "Swamp", 4);
        checkMonarch("no monarch before", 1, PhaseStep.PRECOMBAT_MAIN, playerA, null);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Thorn of the Black Rose");
        checkMonarch("monarch 1", 1, PhaseStep.PRECOMBAT_MAIN, playerA, playerA);
        castSpell(2, PhaseStep.PRECOMBAT_MAIN, playerD, "Thorn of the Black Rose");
        checkMonarch("monarch 2", 2, PhaseStep.PRECOMBAT_MAIN, playerD, playerD);
        setStopAt(2, PhaseStep.END_TURN);
        execute();
    "#;
    let r = execute_single_java_test(
        "MonarchTest.java",
        "testMonarchByTrigger",
        "CardTestCommander4Players",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn wand_of_the_worldsoul_grants_next_spell_convoke() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Wand of the Worldsoul", 1);
        addCard(Zone.HAND, playerA, "Blooming Blast", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Runeclaw Bear", 2);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: The next spell you cast this turn");
        checkPlayableAbility("convoke", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Blooming Blast", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTappedCount("Wand of the Worldsoul", true, 1);
    "#;
    let r = execute_single_java_test(
        "WandConvokeTest.java",
        "testWandNextSpellConvoke",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn roon_exiles_target_creature_on_two_mana_activation() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Roon of the Hidden Realm", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Perplexing Chimera", 1);
        activateAbility(2, PhaseStep.POSTCOMBAT_MAIN, playerA, "{2}", "Perplexing Chimera");
        setStopAt(2, PhaseStep.END_TURN);
        execute();
        assertTapped("Roon of the Hidden Realm", true);
        assertPermanentCount(playerB, "Perplexing Chimera", 0);
        assertExileCount("Perplexing Chimera", 1);
    "#;
    let r = execute_single_java_test("RoonTest.java", "testRoonExile", "CardTestPlayerBase", body);
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn palace_sentinels_and_throne_crown_monarch() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Palace Sentinels", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Palace Sentinels");
        checkMonarch("after sentinels", 1, PhaseStep.PRECOMBAT_MAIN, playerA, playerA);
        addCard(Zone.BATTLEFIELD, playerB, "Throne of the High City", 1);
        activateAbility(2, PhaseStep.PRECOMBAT_MAIN, playerB, "{4}, {T}, Sacrifice Throne of the High City: You become the monarch.");
        checkMonarch("after throne", 2, PhaseStep.PRECOMBAT_MAIN, playerB, playerB);
        setStopAt(2, PhaseStep.END_TURN);
        execute();
    "#;
    let r = execute_single_java_test(
        "ThroneMonarchTest.java",
        "testThroneCrowns",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}
