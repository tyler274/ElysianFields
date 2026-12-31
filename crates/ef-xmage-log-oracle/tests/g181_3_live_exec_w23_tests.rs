//! Wave G181.3 integration tests for mass graveyard-to-battlefield Aura return
//! (CR 303.4f/g via `Replenish`, `Retether`, `Open the Vaults`), tightened
//! cycling-granter detection (CR 702.29), newly hydrated Wave 23 staples/tokens,
//! unhydrated sentinel hygiene, and honest mismatch reporting.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn retether_returns_aura_when_creature_present_cr303_4f() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.GRAVEYARD, playerA, "Glasswing Grace");
        addCard(Zone.HAND, playerA, "Retether");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Retether");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Glasswing Grace", 1);
        assertGraveyardCount(playerA, "Glasswing Grace", 0);
        assertGraveyardCount(playerA, "Retether", 1);
    "#;
    let res = execute_single_java_test(
        "Wave181RetetherTest.java",
        "testRetetherAttachesAura",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn retether_leaves_aura_in_graveyard_without_creature_cr303_4g() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        addCard(Zone.GRAVEYARD, playerA, "Glasswing Grace");
        addCard(Zone.HAND, playerA, "Retether");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Retether");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Glasswing Grace", 0);
        assertGraveyardCount(playerA, "Glasswing Grace", 1);
    "#;
    let res = execute_single_java_test(
        "Wave181RetetherEmptyTest.java",
        "testRetetherNoCreature",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn open_the_vaults_returns_artifacts_and_enchantments_from_all_gys() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 6);
        addCard(Zone.GRAVEYARD, playerA, "Sol Ring");
        addCard(Zone.GRAVEYARD, playerB, "Glorious Anthem");
        addCard(Zone.HAND, playerA, "Open the Vaults");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Open the Vaults");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Sol Ring", 1);
        assertPermanentCount(playerB, "Glorious Anthem", 1);
        assertGraveyardCount(playerA, "Sol Ring", 0);
        assertGraveyardCount(playerB, "Glorious Anthem", 0);
    "#;
    let res = execute_single_java_test(
        "Wave181OpenTheVaultsTest.java",
        "testOpenTheVaultsAllGys",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ancient_excavation_cycles_and_fluctuator_does_not_grant_cycling() {
    let cycle_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.HAND, playerA, "Ancient Excavation");
        addCard(Zone.LIBRARY, playerA, "Forest");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "cycling");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Ancient Excavation", 1);
        assertHandCount(playerA, "Forest", 1);
    "#;
    let ok = execute_single_java_test(
        "Wave181CyclingTest.java",
        "testAncientExcavationCycles",
        "CardTestPlayerBase",
        cycle_body,
    );
    assert_eq!(ok.bucket, LiveExecBucket::Pass, "got {ok:?}");

    let non_granter_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Fluctuator");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Forest");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "cycling");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
    "#;
    let no_grant = execute_single_java_test(
        "Wave181CyclingNonGranterTest.java",
        "testFluctuatorDoesNotGrantCycling",
        "CardTestPlayerBase",
        non_granter_body,
    );
    assert_eq!(
        no_grant.bucket,
        LiveExecBucket::UnsupportedCall,
        "Fluctuator must not falsely grant cycling; got {no_grant:?}"
    );
    assert_eq!(no_grant.primary_reason, "unmodeled_ability:cycling");
}

#[test]
fn wave23_staples_tokens_and_unhydrated_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Arcades, the Strategist");
        addCard(Zone.BATTLEFIELD, playerA, "Khenra Eternal");
        addCard(Zone.BATTLEFIELD, playerA, "Saruman of Many Colors");
        addCard(Zone.BATTLEFIELD, playerA, "Soldier Token");
        addCard(Zone.BATTLEFIELD, playerA, "Angel Token");
        addCard(Zone.BATTLEFIELD, playerA, "Vampire Token");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Arcades, the Strategist", 3, 5);
        assertAbility(playerA, "Arcades, the Strategist", FlyingAbility.getInstance(), true);
        assertAbility(playerA, "Arcades, the Strategist", VigilanceAbility.getInstance(), true);
        assertPowerToughness(playerA, "Khenra Eternal", 2, 2);
        assertPowerToughness(playerA, "Saruman of Many Colors", 5, 4);
        assertPowerToughness(playerA, "Soldier Token", 1, 1);
        assertPowerToughness(playerA, "Angel Token", 4, 4);
        assertAbility(playerA, "Angel Token", FlyingAbility.getInstance(), true);
        assertPowerToughness(playerA, "Vampire Token", 1, 1);
        assertAbility(playerA, "Vampire Token", LifelinkAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "Wave181StaplesTest.java",
        "testWave23StaplesAndTokens",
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
fn retether_empty_bf_mismatch_reported_honestly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        addCard(Zone.GRAVEYARD, playerA, "Glasswing Grace");
        addCard(Zone.HAND, playerA, "Retether");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Retether");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Glasswing Grace", 1);
    "#;
    let res = execute_single_java_test(
        "Wave181MismatchTest.java",
        "testRetetherNoCreatureHonestMismatch",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}
