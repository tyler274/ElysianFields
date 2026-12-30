#![forbid(unsafe_code)]

use ef_mtg_oracle::full_builtin_card_registry;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, builtin_catalog_card_count, execute_single_java_test,
};

#[test]
fn full_builtin_registry_is_deterministic_and_wired_into_executor() {
    let reg_a = full_builtin_card_registry();
    let reg_b = full_builtin_card_registry();
    assert_eq!(reg_a.len(), reg_b.len());
    assert!(reg_a.len() >= 100);
    assert!(builtin_catalog_card_count() >= reg_a.len());

    let names_a: Vec<String> = reg_a.all().map(|bp| bp.name.clone()).collect();
    let names_b: Vec<String> = reg_b.all().map(|bp| bp.name.clone()).collect();
    assert_eq!(names_a, names_b);
    assert!(names_a.iter().any(|n| n == "Think Twice"));
    assert!(names_a.iter().any(|n| n == "Skyline Cascade"));
    assert!(names_a.iter().any(|n| n == "Serra Angel"));
}

#[test]
fn supports_check_graveyard_life_counters_ability_not_subtype_and_concede() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerB, "Skyline Cascade");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.P1P1, 2);
        checkGraveyardCount("bolt in gy", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", 1);
        checkGraveyardCount("total gy", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 1);
        checkLife("after bolt", 1, PhaseStep.PRECOMBAT_MAIN, playerB, 17);
        checkPermanentCounters("bear counters", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.P1P1, 2);
        checkAbility("serra flies", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Serra Angel", FlyingAbility.class, true);
        checkAbility("serra no trample", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Serra Angel", TrampleAbility.class, false);
        assertNotSubtype("Grizzly Bears", SubType.ANGEL);
        assertNotSubtype(playerA, "Serra Angel", SubType.BEAR);
        concede(1, PhaseStep.POSTCOMBAT_MAIN, playerB);
        assertPermanentCount(playerB, "Skyline Cascade", 0);
    "#;

    let res = execute_single_java_test("g155_test.java", "G155::top7", "CardTestPlayerBase", body);
    assert_eq!(
        res.bucket,
        LiveExecBucket::Pass,
        "unexpected result: {res:?}"
    );
    assert_eq!(res.assertions_checked, 9);
}

#[test]
fn check_mana_pool_tracks_color_channels_and_reports_honest_mismatch() {
    let pass_body = r#"
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Forest");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {G}.");
        checkManaPool("has green", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "G", 1);
        checkManaPool("no red", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "R", 0);
    "#;
    let pass_res = execute_single_java_test(
        "g155_mana.java",
        "G155::mana_pass",
        "CardTestPlayerBase",
        pass_body,
    );
    assert_eq!(pass_res.bucket, LiveExecBucket::Pass, "{pass_res:?}");

    let fail_body = r#"
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Plains");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {W}.");
        checkManaPool("wrong color", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "G", 1);
    "#;
    let fail_res = execute_single_java_test(
        "g155_mana.java",
        "G155::mana_fail",
        "CardTestPlayerBase",
        fail_body,
    );
    assert_eq!(
        fail_res.bucket,
        LiveExecBucket::EngineMismatch,
        "{fail_res:?}"
    );
    let mm = fail_res.mismatch.expect("mismatch expected");
    assert_eq!(mm.kind, "checkManaPool");
    assert_eq!(mm.expected, "1");
    assert_eq!(mm.actual, "0");
}

#[test]
fn assert_not_subtype_and_etb_tapped_land_from_catalog_are_accurate() {
    let neg_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel");
        assertNotSubtype(playerA, "Serra Angel", SubType.ANGEL);
    "#;
    let neg_res = execute_single_java_test(
        "g155_sub.java",
        "G155::not_subtype_fail",
        "CardTestPlayerBase",
        neg_body,
    );
    assert_eq!(
        neg_res.bucket,
        LiveExecBucket::EngineMismatch,
        "{neg_res:?}"
    );
    let mm = neg_res.mismatch.expect("mismatch expected");
    assert_eq!(mm.kind, "assertSubtype");
    assert_eq!(mm.expected, "false");
    assert_eq!(mm.actual, "true");

    let tap_body = r#"
        addCard(Zone.HAND, playerA, "Bojuka Bog");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bojuka Bog");
        assertTapped(playerA, "Bojuka Bog", true);
        assertType(playerA, "Bojuka Bog", CardType.LAND, true);
    "#;
    let tap_res = execute_single_java_test(
        "g155_tap.java",
        "G155::bojuka_etb_tapped",
        "CardTestPlayerBase",
        tap_body,
    );
    assert_eq!(tap_res.bucket, LiveExecBucket::Pass, "{tap_res:?}");

    let land_body = r#"
        addCard(Zone.HAND, playerA, "Skyline Cascade");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Skyline Cascade");
        assertPermanentCount(playerA, "Skyline Cascade", 1);
        assertType(playerA, "Skyline Cascade", CardType.LAND, true);
    "#;
    let land_res = execute_single_java_test(
        "g155_land.java",
        "G155::skyline_catalog_land",
        "CardTestPlayerBase",
        land_body,
    );
    assert_eq!(land_res.bucket, LiveExecBucket::Pass, "{land_res:?}");
}
