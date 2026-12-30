//! Integration tests for Wave G166.1 live batch executor upgrades:
//! `assertEmblemCount` (2- and 3-arg forms), `addCustomEffect_TargetDamage`,
//! cross-seat `target destroy`, and generic `: untap` / `: draw` / `: gain N life`
//! activated-ability clauses.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn assert_emblem_count_tracks_add_emblem_and_loyalty_ultimate() {
    let body = r#"
        addEmblem(playerA, "Elspeth Emblem");
        assertEmblemCount(playerA, 1);
        assertEmblemCount(playerA, "Elspeth", 1);
        assertEmblemCount(playerB, 0);
        addCard(Zone.BATTLEFIELD, playerB, "Jace Beleren", 1);
        addCounters(1, PhaseStep.UPKEEP, playerB, "Jace Beleren", CounterType.LOYALTY, 8);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerB, "-8: You get an emblem with");
        assertEmblemCount(playerB, 1);
    "#;
    let res = execute_single_java_test(
        "EmblemCountTest.java",
        "testEmblemCountTwoAndThreeArg",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}

#[test]
fn custom_effect_target_damage_hits_player_and_creature_with_sba() {
    let body_player = r#"
        addCustomEffect_TargetDamage(playerA, 7);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "target damage", playerB);
        assertLife(playerB, 13);
    "#;
    let res_p = execute_single_java_test(
        "TargetDamageTest.java",
        "testTargetDamagePlayer",
        "CardTestPlayerBase",
        body_player,
    );
    assert_eq!(res_p.bucket, LiveExecBucket::Pass, "got: {res_p:?}");

    let body_creature = r#"
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears", 1);
        addCustomEffect_TargetDamage(playerA, 3);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "target damage", "Grizzly Bears");
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res_c = execute_single_java_test(
        "TargetDamageTest.java",
        "testTargetDamageCreatureLethalSba",
        "CardTestPlayerBase",
        body_creature,
    );
    assert_eq!(res_c.bucket, LiveExecBucket::Pass, "got: {res_c:?}");
}

#[test]
fn generic_activated_untap_draw_and_gain_life_clauses() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1, true);
        addCard(Zone.LIBRARY, playerA, "Plains", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}{U}: Untap", "Mountain");
        assertTapped(playerA, "Mountain", false);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}: Draw a card");
        assertHandCount(playerA, "Plains", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}: You gain 4 life");
        assertLife(playerA, 24);
    "#;
    let res = execute_single_java_test(
        "GenericActivatedTest.java",
        "testUntapDrawGainLife",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got: {res:?}");
}
