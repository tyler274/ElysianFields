//! Wave G170.1 tests: conditional ETB-tapped lands (slow, fast, castle, tango),
//! Convoke playability & Conspire spell copy (CR 702.51, CR 702.77), Soulbond
//! pairing on cast & ETB (CR 702.95), and Scry + draw (`Preordain`).

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn etb_tapped_unless_slow_fast_and_castle_lands() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Deathcap Glade", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 1);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Deathcap Glade");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertTapped("Deathcap Glade", true);
    "#;
    let r1 = execute_single_java_test("SlowNotMetTest.java", "t1", "CardTestPlayerBase", body);
    assert_eq!(r1.bucket, LiveExecBucket::Pass, "got: {r1:?}");

    let body2 = r#"
        addCard(Zone.HAND, playerA, "Deathcap Glade", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Deathcap Glade");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertTapped("Deathcap Glade", false);
    "#;
    let r2 = execute_single_java_test("SlowMetTest.java", "t2", "CardTestPlayerBase", body2);
    assert_eq!(r2.bucket, LiveExecBucket::Pass, "got: {r2:?}");

    let body3 = r#"
        addCard(Zone.HAND, playerA, "Blackcleave Cliffs", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 3);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Blackcleave Cliffs");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertTapped("Blackcleave Cliffs", true);
    "#;
    let r3 = execute_single_java_test("FastNotMetTest.java", "t3", "CardTestPlayerBase", body3);
    assert_eq!(r3.bucket, LiveExecBucket::Pass, "got: {r3:?}");

    let body4 = r#"
        addCard(Zone.HAND, playerA, "Castle Ardenvale", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Castle Ardenvale");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertTapped("Castle Ardenvale", false);
    "#;
    let r4 = execute_single_java_test("CastleMetTest.java", "t4", "CardTestPlayerBase", body4);
    assert_eq!(r4.bucket, LiveExecBucket::Pass, "got: {r4:?}");
}

#[test]
fn convoke_check_playable_and_conspire_copy_damage() {
    let body_convoke = r#"
        addCard(Zone.HAND, playerA, "Stoke the Flames", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Raging Goblin", 4);
        checkPlayableAbility("convoke", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Stoke the Flames", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let r1 = execute_single_java_test("ConvokeTest.java", "t1", "CardTestPlayerBase", body_convoke);
    assert_eq!(r1.bucket, LiveExecBucket::Pass, "got: {r1:?}");

    let body_conspire = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Roughrider", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Raging Goblin", 1);
        addCard(Zone.HAND, playerA, "Burn Trail", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Burn Trail", playerB);
        setChoice(playerA, true);
        setChoice(playerA, "Goblin Roughrider^Raging Goblin");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 14);
    "#;
    let r2 = execute_single_java_test(
        "ConspireTest.java",
        "t2",
        "CardTestPlayerBase",
        body_conspire,
    );
    assert_eq!(r2.bucket, LiveExecBucket::Pass, "got: {r2:?}");
}

#[test]
fn soulbond_trusted_forcemage_pairs_on_cast_and_etb() {
    let body1 = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Elite Vanguard", 1);
        addCard(Zone.HAND, playerA, "Trusted Forcemage", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 3);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Trusted Forcemage");
        setChoice(playerA, true);
        setChoice(playerA, "Elite Vanguard");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPowerToughness(playerA, "Trusted Forcemage", 3, 3);
        assertPowerToughness(playerA, "Elite Vanguard", 3, 2);
    "#;
    let r1 = execute_single_java_test("SoulbondCastTest.java", "t1", "CardTestPlayerBase", body1);
    assert_eq!(r1.bucket, LiveExecBucket::Pass, "got: {r1:?}");

    let body2 = r#"
        addCard(Zone.HAND, playerA, "Elite Vanguard", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Trusted Forcemage", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Elite Vanguard");
        setChoice(playerA, true);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPowerToughness(playerA, "Trusted Forcemage", 3, 3);
        assertPowerToughness(playerA, "Elite Vanguard", 3, 2);
    "#;
    let r2 = execute_single_java_test("SoulbondEtbTest.java", "t2", "CardTestPlayerBase", body2);
    assert_eq!(r2.bucket, LiveExecBucket::Pass, "got: {r2:?}");
}

#[test]
fn scry_preordain_draws_cleanly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 1);
        addCard(Zone.HAND, playerA, "Preordain", 1);
        addCard(Zone.LIBRARY, playerA, "Plains", 3);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Preordain");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 1);
        assertGraveyardCount(playerA, "Preordain", 1);
    "#;
    let r = execute_single_java_test("ScryPreordainTest.java", "t1", "CardTestPlayerBase", body);
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}
