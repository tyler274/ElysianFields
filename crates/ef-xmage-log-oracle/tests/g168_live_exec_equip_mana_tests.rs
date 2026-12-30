//! Wave G168.1 tests: newly hydrated Equipment & Reconfigure cards,
//! Exhaust mana abilities, Sacrifice mana abilities, and conditional/any-type
//! mana source selection.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn exhaust_mana_ability_adds_three_mana_without_stack() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Loot, the Pathfinder", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 1);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Exhaust &mdash; {G}");
        checkStackSize("no stack", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 0);
        checkManaPool("mana", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "G", 3);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "ExhaustManaAbilityTest.java",
        "test_ManaExhaust_IsManaAbility",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn sacrifice_mana_ability_moves_source_to_graveyard_and_adds_mana() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Blood Pet", 1);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sacrifice Blood Pet: Add {B}");
        checkManaPool("black mana", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "B", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Blood Pet", 0);
        assertGraveyardCount(playerA, "Blood Pet", 1);
    "#;
    let res = execute_single_java_test(
        "SacrificeManaTest.java",
        "testBloodPetSacrificeMana",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn hydrated_equipment_and_reconfigure_attach_cleanly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Oathkeeper, Takeno's Daisho", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Devoted Retainer", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip", "Devoted Retainer");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPowerToughness(playerA, "Devoted Retainer", 4, 2);
    "#;
    let res = execute_single_java_test(
        "OathkeeperTest.java",
        "testEquipOathkeeper",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");

    let body_reconfig = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Bronzeplate Boar", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Equip", "Grizzly Bears");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 5, 4);
    "#;
    let res_r = execute_single_java_test(
        "ReconfigureTest.java",
        "testEquipReconfigure",
        "CardTestPlayerBase",
        body_reconfig,
    );
    assert_eq!(res_r.bucket, LiveExecBucket::Pass, "got: {res_r:?}");
}

#[test]
fn yavimaya_coast_and_pillar_of_the_paruns_produce_colored_mana() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Yavimaya Coast", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Pillar of the Paruns", 1);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {G}");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add one mana of any color");
        checkManaPool("green", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "G", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTappedCount("Yavimaya Coast", true, 1);
        assertTappedCount("Pillar of the Paruns", true, 1);
    "#;
    let res = execute_single_java_test(
        "ConditionalManaTest.java",
        "testColoredManaSources",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}
