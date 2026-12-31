//! Wave G183.3 integration tests for team-pump + keyword-grant ETB/spell
//! resolution (`Craterhoof Behemoth`, `Triumph of the Hordes`), verified
//! front-face static keywords, Wave 25 tokens (including CR 704.5f 0/0 SBA),
//! unhydrated sentinel hygiene, and honest mismatch reporting.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn craterhoof_behemoth_etb_pumps_team_and_grants_trample() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 8);
        addCard(Zone.BATTLEFIELD, playerA, "Elite Vanguard");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerB, "Goblin Piker");
        addCard(Zone.HAND, playerA, "Craterhoof Behemoth");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Craterhoof Behemoth");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Craterhoof Behemoth", 8, 8);
        assertPowerToughness(playerA, "Elite Vanguard", 5, 4);
        assertPowerToughness(playerA, "Grizzly Bears", 5, 5);
        assertAbility(playerA, "Craterhoof Behemoth", TrampleAbility.getInstance(), true);
        assertAbility(playerA, "Elite Vanguard", TrampleAbility.getInstance(), true);
        assertAbility(playerA, "Grizzly Bears", TrampleAbility.getInstance(), true);
        assertAbility(playerB, "Goblin Piker", TrampleAbility.getInstance(), false);
    "#;
    let res = execute_single_java_test(
        "Wave183CraterhoofTest.java",
        "testCraterhoofEtb",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn triumph_of_the_hordes_pumps_team_and_grants_trample_and_infect() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Triumph of the Hordes");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Triumph of the Hordes");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 3, 3);
        assertAbility(playerA, "Grizzly Bears", TrampleAbility.getInstance(), true);
        assertAbility(playerA, "Grizzly Bears", InfectAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "Wave183TriumphTest.java",
        "testTriumphOfTheHordes",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave25_front_face_static_keywords_resolve_cleanly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Sepulchral Primordial");
        addCard(Zone.BATTLEFIELD, playerA, "Shriekmaw");
        addCard(Zone.BATTLEFIELD, playerA, "Mikaeus, the Unhallowed");
        addCard(Zone.BATTLEFIELD, playerA, "Ichor Rats");
        addCard(Zone.BATTLEFIELD, playerA, "Sludge Titan");
        addCard(Zone.BATTLEFIELD, playerA, "Thing in the Ice");
        addCard(Zone.BATTLEFIELD, playerA, "Tamiyo, Inquisitive Student");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertAbility(playerA, "Sepulchral Primordial", IntimidateAbility.getInstance(), true);
        assertAbility(playerA, "Shriekmaw", FearAbility.getInstance(), true);
        assertAbility(playerA, "Mikaeus, the Unhallowed", IntimidateAbility.getInstance(), true);
        assertAbility(playerA, "Ichor Rats", InfectAbility.getInstance(), true);
        assertAbility(playerA, "Sludge Titan", TrampleAbility.getInstance(), true);
        assertAbility(playerA, "Thing in the Ice", DefenderAbility.getInstance(), true);
        assertAbility(playerA, "Tamiyo, Inquisitive Student", FlyingAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "Wave183KeywordsTest.java",
        "testFrontFaceStaticKeywords",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave25_tokens_and_unhydrated_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Elephant Token");
        addCard(Zone.BATTLEFIELD, playerA, "Goblin Token");
        addCard(Zone.BATTLEFIELD, playerA, "Snake Token");
        addCard(Zone.BATTLEFIELD, playerA, "Citizen Token");
        addCard(Zone.BATTLEFIELD, playerA, "Borg Token");
        addCard(Zone.BATTLEFIELD, playerA, "Officer Token");
        addCard(Zone.BATTLEFIELD, playerA, "Monk Token");
        addCard(Zone.BATTLEFIELD, playerA, "Elemental Token");
        addCard(Zone.BATTLEFIELD, playerA, "Hydra Token");
        addCard(Zone.BATTLEFIELD, playerA, "Ooze Token");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.HAND, playerA, "Shock");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Elephant Token", 3, 3);
        assertPowerToughness(playerA, "Goblin Token", 1, 1);
        assertPowerToughness(playerA, "Snake Token", 1, 1);
        assertPowerToughness(playerA, "Citizen Token", 1, 1);
        assertPowerToughness(playerA, "Borg Token", 2, 2);
        assertPowerToughness(playerA, "Officer Token", 1, 1);
        assertPowerToughness(playerA, "Monk Token", 1, 1);
        assertPowerToughness(playerA, "Elemental Token", 1, 1);
        assertPermanentCount(playerA, "Hydra Token", 0);
        assertPermanentCount(playerA, "Ooze Token", 0);
    "#;
    let res = execute_single_java_test(
        "Wave183TokensTest.java",
        "testWave25Tokens",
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

#[test]
fn craterhoof_does_not_buff_opponent_creatures_honest_mismatch() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 8);
        addCard(Zone.BATTLEFIELD, playerB, "Goblin Piker");
        addCard(Zone.HAND, playerA, "Craterhoof Behemoth");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Craterhoof Behemoth");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertAbility(playerB, "Goblin Piker", TrampleAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "Wave183MismatchTest.java",
        "testCraterhoofOpponentMismatch",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}
