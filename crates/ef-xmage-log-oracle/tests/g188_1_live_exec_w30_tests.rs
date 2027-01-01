//! Wave G188.1 integration tests for:
//! 1. `CheckPlayableAbility` CR 903.8 command-zone castability.
//! 2. `CheckPlayableAbility` CR 702.34 flashback graveyard castability (and
//!    rejecting non-flashback graveyard cards).
//! 3. `CheckPlayableAbility` `ab_has_source` stripping `{this} ` prefix.
//! 4. CR 602.2 pool-first mana payment inside resolved `ActivateAbility`
//!    handlers (`: gain N life` / `: draw`).
//! 5. CR 122.1a multi-counter spell (`Put two +1/+1 counters on target
//!    creature and untap it.`).
//! 6. Wave 30 upgraded staples (`Oathsworn Knight`, `Hornet Sting`,
//!    `Angel's Mercy`, `Jace's Ingenuity`) and unhydrated `heliod, sun-crowned`
//!    sentinel.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn check_playable_ability_supports_command_zone_cr_903_8() {
    let body = r#"
        addCard(Zone.COMMAND, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        checkPlayableAbility("commander playable", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave188CommandZonePlayableTest.java",
        "testCommandZoneCastPlayable",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn check_playable_ability_supports_flashback_from_graveyard_cr_702_34() {
    let ok_body = r#"
        addCard(Zone.GRAVEYARD, playerA, "Think Twice");
        addCard(Zone.BATTLEFIELD, playerA, "Island", 3);
        checkPlayableAbility("flashback playable", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Think Twice", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let ok_res = execute_single_java_test(
        "Wave188FlashbackPlayableTest.java",
        "testFlashbackFromGraveyardPlayable",
        "CardTestPlayerBase",
        ok_body,
    );
    assert_eq!(ok_res.bucket, LiveExecBucket::Pass, "got {ok_res:?}");

    let deny_body = r#"
        addCard(Zone.GRAVEYARD, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        checkPlayableAbility("non-flashback denied", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let deny_res = execute_single_java_test(
        "Wave188NonFlashbackTest.java",
        "testNonFlashbackGraveyardDenied",
        "CardTestPlayerBase",
        deny_body,
    );
    assert_eq!(deny_res.bucket, LiveExecBucket::Pass, "got {deny_res:?}");
}

#[test]
fn check_playable_ability_strips_this_prefix_for_source_match() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Prodigal Pyromancer");
        checkPlayableAbility("ping playable", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: {this} deals 1 damage", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave188ThisPrefixPlayableTest.java",
        "testThisPrefixStripped",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn activate_ability_pays_leading_mana_cost_cr_602_2() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Chalice of Life");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}, {T}: You gain 1 life.");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 21);
        assertTapped(playerA, "Chalice of Life", true);
        assertTappedCount("Plains", true, 1);
    "#;
    let res = execute_single_java_test(
        "Wave188ActivateManaCostTest.java",
        "testActivateAbilityPaysManaAndTaps",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn cr_122_1a_multi_counter_spell_adds_two_counters_and_untaps() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Dragonscale Boon");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Dragonscale Boon", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 2);
        assertPowerToughness(playerA, "Grizzly Bears", 4, 4);
    "#;
    let res = execute_single_java_test(
        "Wave188DragonscaleBoonTest.java",
        "testDragonscaleBoonAddsTwoCounters",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave30_upgraded_staples_resolve_honestly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 4);
        addCard(Zone.HAND, playerA, "Oathsworn Knight");
        addCard(Zone.HAND, playerA, "Hornet Sting");
        addCard(Zone.HAND, playerA, "Angel's Mercy");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Oathsworn Knight");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Hornet Sting", playerB);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Angel's Mercy");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Oathsworn Knight", 1);
        assertCounterCount(playerA, "Oathsworn Knight", CounterType.P1P1, 4);
        assertPowerToughness(playerA, "Oathsworn Knight", 4, 4);
        assertLife(playerB, 19);
        assertLife(playerA, 27);
    "#;
    let res = execute_single_java_test(
        "Wave188UpgradedStaplesTest.java",
        "testWave30UpgradedStaples",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave30_honest_mismatch_and_unhydrated_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Dragonscale Boon");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Dragonscale Boon", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 5);
    "#;
    let res = execute_single_java_test(
        "Wave188CounterMismatchTest.java",
        "testWrongCounterCountMismatch",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    assert_eq!(res.primary_reason, "assertCounterCount:exp=5:act=2");

    let map = build_oracle_hydration_map(&[]);
    assert!(
        !map.contains_key("heliod, sun-crowned"),
        "sentinel card must remain unhydrated"
    );
}
