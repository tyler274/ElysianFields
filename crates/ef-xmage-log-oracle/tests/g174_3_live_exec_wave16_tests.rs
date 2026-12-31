//! Wave G174.3 integration tests for placeholder-catalog backfill precedence,
//! CR 306.5b planeswalker starting loyalty initialization, Gilraen `{2}, {T}`
//! blink exile, `{2}: Transform`, and Strionic Resonator copy trigger tap.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn placeholder_r9_entry_yields_to_hydrated_staple_stats() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Hypnotic Grifter", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Inferno Titan", 1);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Hypnotic Grifter", 1, 2);
        assertPowerToughness(playerA, "Inferno Titan", 6, 6);
    "#;
    let res = execute_single_java_test(
        "Wave16PlaceholderTest.java",
        "testPlaceholderYieldsToHydrated",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn planeswalker_starts_with_printed_loyalty_and_activates_minus() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Chandra, Torch of Defiance", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Craw Wurm", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "-3: deals 4 damage", "Craw Wurm");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount("Chandra, Torch of Defiance", CounterType.LOYALTY, 1);
    "#;
    let res = execute_single_java_test(
        "Wave16LoyaltyTest.java",
        "testChandraStartingLoyalty",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn gilraen_exiles_another_controlled_creature() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Gilraen, Dunedain Protector", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}, {T}: Exile another target creature you control", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped("Gilraen, Dunedain Protector", true);
        assertExileCount("Grizzly Bears", 1);
        assertPermanentCount(playerA, "Grizzly Bears", 0);
    "#;
    let res = execute_single_java_test(
        "Wave16GilraenTest.java",
        "testGilraenExile",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn transform_two_mana_and_strionic_resonator_activate_cleanly() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Alluring Suitor", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Strionic Resonator", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 4);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}: Transform");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}, {T}: Copy target triggered ability");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped("Strionic Resonator", true);
    "#;
    let res = execute_single_java_test(
        "Wave16TwoManaTest.java",
        "testTransformAndResonator",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}
