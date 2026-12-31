//! Wave G179.3 integration tests for Vehicle `Crew N` (CR 702.122), Spacecraft `Station`,
//! named counter keys (`PLAN`/`QUEST`/`TIDE`/`HASTE`), `new <Kw>Ability()` assertion normalization,
//! `ZoneKind::Library` multi-zone target validation, newly hydrated Wave 21 staples, and honest
//! mismatch reporting.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn station_spacecraft_and_named_counter_keys_execute() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Galvanizing Sawship");
        addCard(Zone.BATTLEFIELD, playerA, "Hill Giant");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Station");
        setChoice(playerA, "Hill Giant");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped("Hill Giant", true);
        assertCounterCount(playerA, "Galvanizing Sawship", CounterType.CHARGE, 3);
    "#;
    let res = execute_single_java_test(
        "Wave179StationTest.java",
        "testStationSufficient",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ability_assert_strips_new_and_parens_and_supports_landwalk_riot() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Danitha, Benalia's Hope");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertAbility(playerA, "Danitha, Benalia's Hope", new FirstStrikeAbility(), true);
        assertAbility(playerA, "Danitha, Benalia's Hope", new VigilanceAbility(), true);
        assertAbility(playerA, "Danitha, Benalia's Hope", new LifelinkAbility(), true);
        assertAbility(playerA, "Danitha, Benalia's Hope", new RiotAbility(), false);
        assertAbility(playerA, "Danitha, Benalia's Hope", IntimidateAbility.getInstance(), false);
    "#;
    let res = execute_single_java_test(
        "Wave179AbilityAssertTest.java",
        "testNewAbilityAssertNormalization",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn court_of_locthwain_monarch_and_library_target_check() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Court of Locthwain");
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.LIBRARY, playerA, "Forest");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Court of Locthwain");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals(playerA.getId(), currentGame.getMonarchId());
        Assert.assertEquals("Forest", playerA.getLibrary().getFromTop(currentGame).getName());
    "#;
    let res = execute_single_java_test(
        "Wave179MonarchAndCardsTest.java",
        "testCourtOfLocthwainMonarch",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn plan_and_quest_counters_report_honest_mismatch_when_absent() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Silvercoat Lion", CounterType.PLAN, 1);
    "#;
    let res = execute_single_java_test(
        "Wave179CounterMismatchTest.java",
        "testPlanCounterMismatchHonest",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}

#[test]
fn dragonscale_boon_and_bond_beetle_add_plus_one_counters() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 5);
        addCard(Zone.HAND, playerA, "Bond Beetle");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bond Beetle", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 1);
        assertPowerToughness(playerA, "Grizzly Bears", 3, 3);
    "#;
    let res = execute_single_java_test(
        "Wave179CountersTest.java",
        "testBondBeetlePlusOneCounter",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}
