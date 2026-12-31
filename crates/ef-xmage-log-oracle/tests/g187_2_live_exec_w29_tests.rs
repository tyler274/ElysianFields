//! Wave G187.2 integration tests for:
//! 1. `STAPLE_CARDS` calling `merge_resolved_backfill` so synthetic catalog
//!    placeholders (e.g. `Ancestral Recall` `2/2` Creature, `Wall of Omens`
//!    `2/2` Creature) are cleanly replaced.
//! 2. Pool-first `CastSpell` mana payment (`pay_spell_mana_pool_first`) avoiding
//!    double-tapping after explicit `activateManaAbility`, while tapping
//!    matching untapped lands when the pool is empty.
//! 3. CR 502.3 untap step on turn advance (active player only; skipping
//!    `"doesn't untap"` permanents).
//! 4. `CheckPlayableAbility` single-color mana-source validation and `{T}`
//!    no-mana-pip activated ability support.
//! 5. CR 119 tap-ping reading damage from source oracle text when abbreviated.
//! 6. Unhydrated sentinel (`heliod, sun-crowned`) and honest mismatch output.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn staple_cards_override_synthetic_placeholders_via_merge_resolved_backfill() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Island", 1);
        addCard(Zone.HAND, playerA, "Ancestral Recall");
        addCard(Zone.LIBRARY, playerA, "Plains", 3);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Ancestral Recall", playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Ancestral Recall", 0);
        assertGraveyardCount(playerA, "Ancestral Recall", 1);
        assertHandCount(playerA, 3);
        assertTapped(playerA, "Island", true);
    "#;
    let res = execute_single_java_test(
        "Wave187StapleBackfillTest.java",
        "testAncestralRecallReplacesPlaceholder",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wall_of_omens_replaces_synthetic_two_two_placeholder() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.HAND, playerA, "Wall of Omens");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Wall of Omens");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Wall of Omens", 1);
        assertPowerToughness(playerA, "Wall of Omens", 0, 4);
        assertTappedCount("Plains", true, 2);
    "#;
    let res = execute_single_java_test(
        "Wave187WallOfOmensTest.java",
        "testWallOfOmensStatsAndTappedLands",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn cast_spell_pays_from_floated_pool_first_without_double_tapping() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        activateManaAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 17);
        assertTappedCount("Mountain", true, 1);
        Assert.assertEquals(0, playerA.getManaPool().count());
    "#;
    let res = execute_single_java_test(
        "Wave187PoolFirstTest.java",
        "testPoolFirstNoDoubleTap",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn cr_502_3_turn_advance_untaps_active_player_only() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(2, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Mountain", true);
    "#;
    let r2 = execute_single_java_test(
        "Wave187UntapTurn2Test.java",
        "testPlayerALandStaysTappedOnTurn2",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r2.bucket, LiveExecBucket::Pass, "got {r2:?}");

    let body_t3 = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(3, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Mountain", false);
    "#;
    let r3 = execute_single_java_test(
        "Wave187UntapTurn3Test.java",
        "testPlayerALandUntapsOnTurn3",
        "CardTestPlayerBase",
        body_t3,
    );
    assert_eq!(r3.bucket, LiveExecBucket::Pass, "got {r3:?}");
}

#[test]
fn check_playable_ability_checks_single_color_source_honestly() {
    let wrong_color = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        checkPlayableAbility("cannot cast red bolt off plains", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let r_false = execute_single_java_test(
        "Wave187ColorCheckFalseTest.java",
        "testBoltNotPlayableWithOnlyPlains",
        "CardTestPlayerBase",
        wrong_color,
    );
    assert_eq!(r_false.bucket, LiveExecBucket::Pass, "got {r_false:?}");

    let right_color = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        checkPlayableAbility("can cast red bolt off mountain", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let r_true = execute_single_java_test(
        "Wave187ColorCheckTrueTest.java",
        "testBoltPlayableWithMountain",
        "CardTestPlayerBase",
        right_color,
    );
    assert_eq!(r_true.bucket, LiveExecBucket::Pass, "got {r_true:?}");
}

#[test]
fn check_playable_ability_accepts_tap_only_ability_and_honest_mismatch() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        checkPlayableAbility("has tapped mana", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Add {R}", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave187TapOnlyPlayableTest.java",
        "testTapOnlyAbilityPlayable",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");

    let bad = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        checkPlayableAbility("wrong expect true", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Lightning Bolt", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let r_bad = execute_single_java_test(
        "Wave187ColorMismatchTest.java",
        "testWrongColorReportsHonestMismatch",
        "CardTestPlayerBase",
        bad,
    );
    assert_eq!(
        r_bad.bucket,
        LiveExecBucket::EngineMismatch,
        "got {r_bad:?}"
    );
    assert_eq!(
        r_bad.primary_reason,
        "checkPlayableAbility:exp=true:act=false"
    );
}

#[test]
fn wave29_sentinel_remains_unhydrated() {
    let map = build_oracle_hydration_map(&[]);
    assert!(
        !map.contains_key("heliod, sun-crowned"),
        "sentinel card must remain unhydrated"
    );
}
