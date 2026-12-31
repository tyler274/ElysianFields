//! Wave G175.1 integration tests for unhydrated placeholder backfill (Kalonian Tusker,
//! Void Winnower, Char, Gut Shot), Shadowmoor/Eventide filter lands, Flashback spells,
//! and generic `{2}, Sacrifice` Clue/draw activation.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn hydrated_wave17_placeholders_override_2_2_green_entries() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Kalonian Tusker", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Void Winnower", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Sengir Vampire", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Kalonian Tusker", 3, 3);
        assertPowerToughness(playerA, "Void Winnower", 11, 9);
        assertPowerToughness(playerA, "Sengir Vampire", 4, 4);
    "#;
    let res = execute_single_java_test(
        "Wave17PlaceholderStatsTest.java",
        "testPlaceholderStats",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn filter_land_and_clue_two_mana_sacrifice_draw() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Graven Cairns", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Clue Token", 1);
        addCard(Zone.LIBRARY, playerA, "Mountain", 1);
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{B/R}, {T}: Add {B}{B}");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}, Sacrifice Clue Token: Draw a card.");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped("Graven Cairns", true);
        assertHandCount(playerA, 1);
    "#;
    let res = execute_single_java_test(
        "Wave17FilterClueTest.java",
        "testFilterAndClue",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn flashback_reckless_charge_pumps_grants_haste_and_exiles() {
    let body = r#"
        addCard(Zone.GRAVEYARD, playerA, "Reckless Charge", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Flashback {2}{R}", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertExileCount("Reckless Charge", 1);
        assertPowerToughness(playerA, "Grizzly Bears", 5, 2);
    "#;
    let res = execute_single_java_test(
        "Wave17FlashbackTest.java",
        "testRecklessChargeFlashback",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn gut_shot_and_char_damage_player_b() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Gut Shot", 1);
        addCard(Zone.HAND, playerA, "Char", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Gut Shot", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Char", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 15);
    "#;
    let res = execute_single_java_test(
        "Wave17BurnTest.java",
        "testGutShotAndChar",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}
