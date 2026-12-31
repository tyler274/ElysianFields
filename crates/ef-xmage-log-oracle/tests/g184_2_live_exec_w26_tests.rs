//! Wave G184.2 integration tests for `Play <land>` and unique-prefix/activated-cost
//! `checkPlayableAbility` checks, `player.getManaPool().count()`,
//! `currentGame.getPlayer(...).getLibrary().size()`, CR 605 `{T}: Add` mana
//! activation, CR 708.2a `using morph`/`using disguise` face-down casting,
//! CR 119/121 tap-ping and tap-draw, Wave 26 lands/tokens, and unhydrated sentinel.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn check_playable_play_land_enforces_one_per_turn_cr305_2() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Swamp");
        checkPlayableAbility("can play land", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Play Swamp", true);
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Swamp");
        checkPlayableAbility("cannot play second land", 1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Play Swamp", false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Swamp", 1);
    "#;
    let res = execute_single_java_test(
        "Wave184PlayLandTest.java",
        "testPlayLandCheckPlayable",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn check_playable_unique_prefix_and_honest_activated_cost() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerA, "Jayemdae Tome");
        checkPlayableAbility("prefix match bolt", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning", true);
        checkPlayableAbility("tome draw affordable", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{4}, {T}: Draw a card.", true);
        checkPlayableAbility("absent ability false", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}, {T}: Exile target creature.", false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave184PrefixCostTest.java",
        "testPrefixAndActivatedCost",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn mana_ability_tap_adds_pool_and_library_query_works() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.LIBRARY, playerA, "Forest", 3);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Mountain", true);
        Assert.assertEquals(1, playerA.getManaPool().count());
        Assert.assertEquals(3, currentGame.getPlayer(playerA.getId()).getLibrary().size());
    "#;
    let res = execute_single_java_test(
        "Wave184ManaPoolQueryTest.java",
        "testManaPoolAndLibraryQuery",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");

    let mm_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertEquals(2, playerA.getManaPool().count());
    "#;
    let mm = execute_single_java_test(
        "Wave184ManaPoolMismatchTest.java",
        "testManaPoolMismatchHonest",
        "CardTestPlayerBase",
        mm_body,
    );
    assert_eq!(mm.bucket, LiveExecBucket::EngineMismatch, "got {mm:?}");
}

#[test]
fn morph_casts_face_down_two_two_creature_cr708_2a() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 3);
        addCard(Zone.HAND, playerA, "Willbender");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Willbender using morph");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Face Down Creature", 1);
        assertPowerToughness(playerA, "Face Down Creature", 2, 2);
        assertTappedCount("Island", true, 3);
    "#;
    let res = execute_single_java_test(
        "Wave184MorphTest.java",
        "testWillbenderUsingMorph",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn tap_ping_and_tap_draw_execute_honestly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Prodigal Sorcerer");
        addCard(Zone.BATTLEFIELD, playerA, "Jayemdae Tome");
        addCard(Zone.LIBRARY, playerA, "Forest");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Prodigal Sorcerer deals 1 damage", playerB);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Draw a card");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Prodigal Sorcerer", true);
        assertTapped(playerA, "Jayemdae Tome", true);
        assertLife(playerB, 19);
        assertHandCount(playerA, "Forest", 1);
    "#;
    let res = execute_single_java_test(
        "Wave184TapPingDrawTest.java",
        "testTapPingAndDraw",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave26_lands_tokens_and_unhydrated_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Eldrazi Temple");
        addCard(Zone.BATTLEFIELD, playerA, "Desert");
        addCard(Zone.BATTLEFIELD, playerA, "Ancient Amphitheater");
        addCard(Zone.BATTLEFIELD, playerA, "Spirit Warrior Token");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Eldrazi Temple", 1);
        assertPermanentCount(playerA, "Desert", 1);
        assertPermanentCount(playerA, "Ancient Amphitheater", 1);
        assertPowerToughness(playerA, "Spirit Warrior Token", 1, 1);
        assertAbility(playerA, "Spirit Warrior Token", FlyingAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "Wave184StaplesTest.java",
        "testWave26LandsAndToken",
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
