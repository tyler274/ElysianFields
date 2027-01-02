//! Wave G242.1 integration tests covering private-helper inlining,
//! clone/copy simulation, direct-damage targeting, non-creature gain-control,
//! class-level int arithmetic, and expanded strict assertions.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::ai_runner::{AiRunnerConfig, AiTestOutcome, run_ai_java_sources};
use ef_xmage_log_oracle::live_batch_executor::OracleCardSpecOverlay;

fn specs() -> BTreeMap<String, OracleCardSpecOverlay> {
    let mut m = BTreeMap::new();
    m.insert(
        "clone".to_owned(),
        OracleCardSpecOverlay {
            name: "Clone".to_owned(),
            card_types: vec!["Creature".to_owned()],
            mana_value: Some(4),
            power: Some(0),
            toughness: Some(0),
            oracle_text: "You may have Clone enter as a copy of any creature on the battlefield."
                .to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "spectral bears".to_owned(),
        OracleCardSpecOverlay {
            name: "Spectral Bears".to_owned(),
            card_types: vec!["Creature".to_owned()],
            mana_value: Some(2),
            power: Some(3),
            toughness: Some(3),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "arbor elf".to_owned(),
        OracleCardSpecOverlay {
            name: "Arbor Elf".to_owned(),
            card_types: vec!["Creature".to_owned()],
            mana_value: Some(1),
            power: Some(1),
            toughness: Some(1),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "island".to_owned(),
        OracleCardSpecOverlay {
            name: "Island".to_owned(),
            card_types: vec!["Land".to_owned()],
            oracle_text: "{T}: Add {U}.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "mountain".to_owned(),
        OracleCardSpecOverlay {
            name: "Mountain".to_owned(),
            card_types: vec!["Land".to_owned()],
            oracle_text: "{T}: Add {R}.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "badlands".to_owned(),
        OracleCardSpecOverlay {
            name: "Badlands".to_owned(),
            card_types: vec!["Land".to_owned()],
            oracle_text: "{T}: Add {B} or {R}.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "swamp".to_owned(),
        OracleCardSpecOverlay {
            name: "Swamp".to_owned(),
            card_types: vec!["Land".to_owned()],
            oracle_text: "{T}: Add {B}.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "annex".to_owned(),
        OracleCardSpecOverlay {
            name: "Annex".to_owned(),
            card_types: vec!["Enchantment".to_owned()],
            subtypes: vec!["Aura".to_owned()],
            mana_value: Some(4),
            oracle_text: "Enchant land\nYou control enchanted land.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    m.insert(
        "bolt".to_owned(),
        OracleCardSpecOverlay {
            name: "Bolt".to_owned(),
            card_types: vec!["Instant".to_owned()],
            mana_value: Some(1),
            oracle_text: "Bolt deals 3 damage to any target.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    m
}

#[test]
fn wave2_clone_gain_control_bolt_inlining_and_class_consts() {
    let java = r#"
public class Wave2ParitySampleTest extends CardTestPlayerBaseWithAIHelps {
    private static final int BOLT_COUNT = 2;

    private void setupCloneBoard() {
        addCard(Zone.HAND, playerA, "Clone", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerA, "Arbor Elf", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Spectral Bears", 1);
    }

    @Test
    public void testCloneCopiesStrongestCreature() {
        setupCloneBoard();
        aiPlayStep(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Spectral Bears", 1);
        assertPermanentCount(playerB, "Spectral Bears", 1);
    }

    @Test
    public void testAnnexStealsMostValuableLand() {
        addCard(Zone.HAND, playerA, "Annex", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Swamp", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Badlands", 1);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Badlands", 1);
        assertPermanentCount(playerB, "Badlands", 0);
    }

    @Test
    public void testPlayAllPriorityCastsMultipleBoltsWithArithmeticAssert() {
        addCard(Zone.HAND, playerA, "Bolt", BOLT_COUNT);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", BOLT_COUNT);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA, true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Bolt", BOLT_COUNT);
        assertLife(playerB, 20 - 3 * BOLT_COUNT);
    }

    @Test
    public void testPlayOnePriorityStopsAfterFirstBolt() {
        addCard(Zone.HAND, playerA, "Bolt", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA, false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Bolt", 1);
        assertLife(playerB, 20 - 3);
    }

    @Test
    public void testManualCastAndExpandedAssertions() {
        addCard(Zone.HAND, playerA, "Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Arbor Elf", 1);
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bolt", "Arbor Elf");
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA, false);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerB, "Arbor Elf", 1);
        assertGraveyardCount(playerA, 1);
    }
}
"#;

    let sources = vec![(
        "basic/Wave2ParitySampleTest.java".to_owned(),
        java.to_owned(),
    )];
    let map = specs();
    let report = run_ai_java_sources(&sources, &map, map.len(), &AiRunnerConfig::default());
    let by_name: BTreeMap<&str, AiTestOutcome> = report
        .cases
        .iter()
        .map(|c| (c.method_name.as_str(), c.outcome))
        .collect();

    assert_eq!(
        by_name["testCloneCopiesStrongestCreature"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testAnnexStealsMostValuableLand"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testPlayAllPriorityCastsMultipleBoltsWithArithmeticAssert"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testPlayOnePriorityStopsAfterFirstBolt"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testManualCastAndExpandedAssertions"],
        AiTestOutcome::Pass
    );
}

#[test]
fn review_m1_m2_m3_multimode_clone_base_pt_and_chronological_checks() {
    let mut map = specs();
    map.insert(
        "dual command".to_owned(),
        OracleCardSpecOverlay {
            name: "Dual Command".to_owned(),
            card_types: vec!["Instant".to_owned()],
            mana_value: Some(3),
            oracle_text: "Choose two -\n* Deal 2 damage to any target.\n* Return target creature card from your graveyard to your hand.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );

    let java = r#"
public class Wave2ReviewSampleTest extends CardTestPlayerBaseWithAIHelps {
    @Test
    public void testMultiModeSpellDoesNotBypassIntoDirectDamage() {
        addCard(Zone.HAND, playerA, "Dual Command", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 3);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, "Dual Command", 1);
        assertLife(playerB, 20);
    }

    @Test
    public void testCloneCopiesPrintedBasePtWithoutCounters() {
        addCard(Zone.HAND, playerA, "Clone", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 4);
        addCard(Zone.BATTLEFIELD, playerB, "Arbor Elf", 1);
        addCounters(1, PhaseStep.UPKEEP, playerB, "Arbor Elf", CounterType.P1P1, 3);
        aiPlayStep(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Arbor Elf", 1);
        assertPowerToughness(playerA, "Arbor Elf", 1, 1);
        assertPowerToughness(playerB, "Arbor Elf", 4, 4);
    }

    @Test
    public void testChronologicalOrderAndInlineCheckCatchLateLand() {
        addCard(Zone.HAND, playerA, "Bolt", 1);
        addCard(Zone.HAND, playerA, "Mountain", 1);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        checkGraveyardCount("before land", 1, PhaseStep.BEGIN_COMBAT, playerA, "Bolt", 0);
        playLand(1, PhaseStep.POSTCOMBAT_MAIN, playerA, "Mountain");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Bolt", 0);
        assertPermanentCount(playerA, "Mountain", 1);
    }

    @Test
    public void testInlineCheckFailsWhenMidTurnStateDiffers() {
        addCard(Zone.HAND, playerA, "Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        checkGraveyardCount("wrong mid-turn", 1, PhaseStep.BEGIN_COMBAT, playerA, "Bolt", 0);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Bolt", 1);
    }
}
"#;

    let sources = vec![(
        "basic/Wave2ReviewSampleTest.java".to_owned(),
        java.to_owned(),
    )];
    let report = run_ai_java_sources(&sources, &map, map.len(), &AiRunnerConfig::default());
    let by_name: BTreeMap<&str, AiTestOutcome> = report
        .cases
        .iter()
        .map(|c| (c.method_name.as_str(), c.outcome))
        .collect();

    assert_eq!(
        by_name["testMultiModeSpellDoesNotBypassIntoDirectDamage"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testCloneCopiesPrintedBasePtWithoutCounters"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testChronologicalOrderAndInlineCheckCatchLateLand"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testInlineCheckFailsWhenMidTurnStateDiffers"],
        AiTestOutcome::Mismatch
    );
}
