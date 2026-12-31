//! Wave G180.3 integration tests for `assertAbilityCount`, `addCustomEffect_TargetBlink`
//! (CR 400.7 exile & return clearing counters/damage), CR 708.2a `Face Down Creature`,
//! newly hydrated Wave 22 staples, and honest mismatch reporting.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn assert_ability_count_checks_mana_saga_and_keywords() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Urza's Saga");
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.BATTLEFIELD, playerA, "Aegis Angel");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertAbilityCount(playerA, "Urza's Saga", ColorlessManaAbility.class, 1);
        assertAbilityCount(playerA, "Urza's Saga", RedManaAbility.class, 0);
        assertAbilityCount(playerA, "Mountain", RedManaAbility.class, 1);
        assertAbilityCount(playerA, "Aegis Angel", FlyingAbility.class, 1);
        assertAbilityCount(playerA, "Aegis Angel", HasteAbility.class, 0);
    "#;
    let res = execute_single_java_test(
        "Wave180AbilityCountTest.java",
        "testAssertAbilityCount",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn target_blink_resets_counters_and_returns_under_owner_control() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 5);
        addCard(Zone.HAND, playerA, "Bond Beetle");
        addCustomEffect_TargetBlink(playerA);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bond Beetle", "Grizzly Bears");
        activateAbility(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "target blink", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 0);
        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
    "#;
    let res = execute_single_java_test(
        "Wave180TargetBlinkTest.java",
        "testTargetBlinkResetsCounters",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn face_down_creature_and_wave22_staples_resolve_cleanly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Face Down Creature");
        addCard(Zone.BATTLEFIELD, playerA, "Ghalta and Mavren");
        addCard(Zone.BATTLEFIELD, playerA, "Barrowgoyf");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Face Down Creature", 2, 2);
        assertPowerToughness(playerA, "Ghalta and Mavren", 12, 12);
        assertAbility(playerA, "Ghalta and Mavren", TrampleAbility.getInstance(), true);
        assertAbility(playerA, "Barrowgoyf", DeathtouchAbility.getInstance(), true);
        assertAbility(playerA, "Barrowgoyf", LifelinkAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "Wave180StaplesTest.java",
        "testFaceDownAndStaples",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn assert_ability_count_catches_real_mismatch_honestly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertAbilityCount(playerA, "Mountain", BlueManaAbility.class, 1);
    "#;
    let res = execute_single_java_test(
        "Wave180MismatchTest.java",
        "testAbilityCountMismatchHonest",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
}

#[test]
fn stroke_of_midnight_destroys_nonland_permanent() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 3);
        addCard(Zone.HAND, playerA, "Stroke of Midnight");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Stroke of Midnight", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test(
        "Wave180StrokeTest.java",
        "testStrokeOfMidnight",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}
