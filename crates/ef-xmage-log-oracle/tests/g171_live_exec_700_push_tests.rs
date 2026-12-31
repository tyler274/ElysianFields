//! Wave G171.1 tests: Cycling (CR 702.29), Hanweir Meld (CR 712.4),
//! Rowan spell-cost discount, and Circle of Protection shield activation.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn cycling_decree_of_pain_discards_draws_and_debuffs() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 5);
        addCard(Zone.HAND, playerA, "Decree of Pain", 1);
        addCard(Zone.LIBRARY, playerA, "Swamp", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Pillarfield Ox", 1);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cycling {3}{B}{B}");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertHandCount(playerA, 1);
        assertGraveyardCount(playerA, "Decree of Pain", 1);
        assertPermanentCount(playerA, "Silvercoat Lion", 0);
        assertPowerToughness(playerB, "Pillarfield Ox", 0, 2);
    "#;
    let r = execute_single_java_test(
        "CyclingTest.java",
        "cycleAndTriggerTest",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn meld_hanweir_creates_writhing_township() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Hanweir Battlements", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Hanweir Garrison", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 5);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{3}{R}{R}");
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertPermanentCount(playerA, "Hanweir, the Writhing Township", 1);
        assertPowerToughness(playerA, "Hanweir, the Writhing Township", 7, 4);
        assertExileCount("Hanweir Battlements", 1);
        assertExileCount("Hanweir Garrison", 1);
    "#;
    let r = execute_single_java_test(
        "MeldTest.java",
        "testHanweirMeld",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn rowan_scion_of_war_discounts_black_spell_cost() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Rowan, Scion of War", 1);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Bog Wraith", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerA);
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{T}: Spells you cast this turn");
        checkPlayableAbility("wraith", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Bog Wraith", true);
        setStopAt(1, PhaseStep.BEGIN_COMBAT);
        execute();
        assertLife(playerA, 17);
        assertTappedCount("Rowan, Scion of War", true, 1);
    "#;
    let r = execute_single_java_test(
        "RowanScionOfWarTest.java",
        "testReducesBlackSpellCost",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}

#[test]
fn circle_of_protection_activates_and_taps_land() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Circle of Protection: Red", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Goblin Piker", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
        activateAbility(2, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}");
        setChoice(playerA, "Goblin Piker");
        setStopAt(2, PhaseStep.POSTCOMBAT_MAIN);
        execute();
        assertTappedCount("Plains", true, 1);
    "#;
    let r = execute_single_java_test(
        "CircleOfProtectionTest.java",
        "testActivateCop",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(r.bucket, LiveExecBucket::Pass, "got: {r:?}");
}
