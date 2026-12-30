//! Wave G169.1 tests: Sacrifice artifact/creature + dies-trigger ping,
//! Flashback pump + keyword grant + exile (CR 702.34a), `{T}: {this} deals`
//! ping damage, and cross-seat `target destroy` on hydrated DFCs.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn sacrifice_artifact_and_creature_dies_ping() {
    let body_art = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Sage of Lat-Nam", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring", 1);
        addCard(Zone.LIBRARY, playerA, "Island", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}, Sacrifice an artifact: Draw a card");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Sol Ring", 0);
        assertGraveyardCount(playerA, "Sol Ring", 1);
        assertHandCount(playerA, 1);
    "#;
    let res_a = execute_single_java_test(
        "SageSacTest.java",
        "testSacArtifactDraw",
        "CardTestPlayerBase",
        body_art,
    );
    assert_eq!(res_a.bucket, LiveExecBucket::Pass, "got: {res_a:?}");

    let body_fiend = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Footlight Fiend", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Phyrexian Vault", 1);
        setChoice(playerA, "Footlight Fiend");
        addTarget(playerA, playerB);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sacrifice a creature: Draw a card");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Footlight Fiend", 1);
        assertLife(playerB, 19);
    "#;
    let res_f = execute_single_java_test(
        "FiendDiesTest.java",
        "testFootlightFiendDiesPing",
        "CardTestPlayerBase",
        body_fiend,
    );
    assert_eq!(res_f.bucket, LiveExecBucket::Pass, "got: {res_f:?}");
}

#[test]
fn flashback_wild_hunger_pumps_grants_trample_and_exiles() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        addCard(Zone.GRAVEYARD, playerA, "Wild Hunger", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Flashback", "Silvercoat Lion");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPowerToughness(playerA, "Silvercoat Lion", 5, 3);
        assertExileCount("Wild Hunger", 1);
    "#;
    let res = execute_single_java_test(
        "FlashbackWildHungerTest.java",
        "testFlashbackWildHunger",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn ping_blood_cultist_destroys_devilthorn_fox() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Blood Cultist", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Devilthorn Fox", 1);
        activateAbility(3, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: {this} deals", "Devilthorn Fox");
        setStopAt(3, PhaseStep.BEGIN_COMBAT);
        execute();
        assertGraveyardCount(playerB, "Devilthorn Fox", 1);
    "#;
    let res = execute_single_java_test(
        "BloodCultistPingTest.java",
        "testBloodCultistPing",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn target_destroy_hits_hydrated_dfc_and_cleans_aura() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Ojer Pakpatiq, Deepest Epoch", 1);
        addCard(Zone.HAND, playerA, "Control Magic", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Control Magic", "Ojer Pakpatiq, Deepest Epoch");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "target destroy", "Ojer Pakpatiq, Deepest Epoch^alt");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Ojer Pakpatiq, Deepest Epoch", 0);
        assertGraveyardCount(playerB, "Ojer Pakpatiq, Deepest Epoch", 1);
        assertGraveyardCount(playerA, "Control Magic", 1);
    "#;
    let res = execute_single_java_test(
        "TargetDestroyDfcTest.java",
        "testDestroyDfcAndAura",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}
