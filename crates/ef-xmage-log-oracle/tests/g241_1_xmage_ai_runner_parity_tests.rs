//! Integration tests for the general XMage AI test harness runner wired to
//! `MinimaxQwen4Bot` and `OracleCardSpecOverlay`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_mtg_bot_ai::CreatureKeywords;
use ef_xmage_log_oracle::ai_runner::{
    AiRunnerConfig, AiTestOutcome, keywords_from_overlay, render_ai_parity_markdown,
    run_ai_java_sources,
};
use ef_xmage_log_oracle::live_batch_executor::OracleCardSpecOverlay;

fn sample_specs() -> BTreeMap<String, OracleCardSpecOverlay> {
    let mut map = BTreeMap::new();
    map.insert(
        "small elf".to_owned(),
        OracleCardSpecOverlay {
            name: "Small Elf".to_owned(),
            card_types: vec!["Creature".to_owned()],
            power: Some(1),
            toughness: Some(1),
            mana_value: Some(1),
            keywords: vec!["Flying".to_owned(), "Vigilance".to_owned()],
            ..OracleCardSpecOverlay::default()
        },
    );
    map.insert(
        "bear guard".to_owned(),
        OracleCardSpecOverlay {
            name: "Bear Guard".to_owned(),
            card_types: vec!["Creature".to_owned()],
            power: Some(2),
            toughness: Some(2),
            mana_value: Some(2),
            keywords: vec!["Reach".to_owned()],
            ..OracleCardSpecOverlay::default()
        },
    );
    map.insert(
        "giant bear".to_owned(),
        OracleCardSpecOverlay {
            name: "Giant Bear".to_owned(),
            card_types: vec!["Creature".to_owned()],
            power: Some(3),
            toughness: Some(3),
            mana_value: Some(3),
            keywords: vec!["Reach".to_owned()],
            ..OracleCardSpecOverlay::default()
        },
    );
    map.insert(
        "plains".to_owned(),
        OracleCardSpecOverlay {
            name: "Plains".to_owned(),
            card_types: vec!["Land".to_owned()],
            ..OracleCardSpecOverlay::default()
        },
    );
    map.insert(
        "removal charm".to_owned(),
        OracleCardSpecOverlay {
            name: "Removal Charm".to_owned(),
            card_types: vec!["Instant".to_owned()],
            mana_value: Some(2),
            oracle_text: "Destroy target creature.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );
    map
}

#[test]
fn keywords_from_overlay_maps_mtgjson_keywords_and_must_block() {
    let mut ov = OracleCardSpecOverlay {
        keywords: vec![
            "Flying".to_owned(),
            "Deathtouch".to_owned(),
            "Lifelink".to_owned(),
        ],
        oracle_text: "This creature blocks each combat if able.".to_owned(),
        ..OracleCardSpecOverlay::default()
    };
    let kw = keywords_from_overlay(&ov);
    assert!(kw.contains(CreatureKeywords::FLYING));
    assert!(kw.contains(CreatureKeywords::DEATHTOUCH));
    assert!(kw.contains(CreatureKeywords::LIFELINK));
    assert!(kw.contains(CreatureKeywords::MUST_BLOCK));

    ov.oracle_text.clear();
    assert!(!keywords_from_overlay(&ov).contains(CreatureKeywords::MUST_BLOCK));
}

#[test]
fn ai_runner_simulates_optimal_block_and_removal_honestly() {
    let block_java = r#"
public class BlockParitySampleTest extends CardTestPlayerBaseWithAIHelps {
    @Test
    public void testOptimalBlockKillsAttacker() {
        addCard(Zone.BATTLEFIELD, playerA, "Small Elf", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Bear Guard", 1);
        attack(1, playerA, "Small Elf");
        aiPlayStep(1, PhaseStep.DECLARE_BLOCKERS, playerB);
        checkBlockers("x1 blocker", 1, playerB, "Bear Guard");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 20);
        assertGraveyardCount(playerA, "Small Elf", 1);
    }

    @Test
    public void testWrongLifeAssertionFailsHonestly() {
        addCard(Zone.BATTLEFIELD, playerA, "Small Elf", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Bear Guard", 1);
        attack(1, playerA, "Small Elf");
        aiPlayStep(1, PhaseStep.DECLARE_BLOCKERS, playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 1);
    }

    @Test
    public void testUnverifiableCallbackIsUnsupported() {
        addCard(Zone.BATTLEFIELD, playerA, "Small Elf", 1);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        runCode("check", 1, PhaseStep.END_TURN, playerA, (info, player, game) -> {});
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 20);
    }

    @Test
    public void testRemovalTargetsOpponentCreature() {
        addCard(Zone.HAND, playerA, "Removal Charm", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Giant Bear", 1);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Giant Bear", 0);
        assertGraveyardCount(playerA, "Removal Charm", 1);
    }
}
"#;

    let specs = sample_specs();
    let cfg = AiRunnerConfig::default();
    let sources = vec![(
        "basic/BlockParitySampleTest.java".to_owned(),
        block_java.to_owned(),
    )];
    let r1 = run_ai_java_sources(&sources, &specs, specs.len(), &cfg);
    let r2 = run_ai_java_sources(&sources, &specs, specs.len(), &cfg);

    assert_eq!(r1.digest_hex, r2.digest_hex);
    assert_eq!(r1.total_tests, 4);
    assert_eq!(r1.passed, 2);
    assert_eq!(r1.mismatch, 1);
    assert_eq!(r1.unsupported, 1);

    let by_name: BTreeMap<&str, AiTestOutcome> = r1
        .cases
        .iter()
        .map(|c| (c.method_name.as_str(), c.outcome))
        .collect();
    assert_eq!(
        by_name["testOptimalBlockKillsAttacker"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testRemovalTargetsOpponentCreature"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testWrongLifeAssertionFailsHonestly"],
        AiTestOutcome::Mismatch
    );
    assert_eq!(
        by_name["testUnverifiableCallbackIsUnsupported"],
        AiTestOutcome::Unsupported
    );

    let md = render_ai_parity_markdown(&r1);
    assert!(md.contains("BlockParitySampleTest.java"));
    assert!(md.contains("| File | Total | PASS | MISMATCH | UNSUPPORTED |"));
    assert!(md.is_ascii());
}

#[test]
fn review_m1_m2_m3_fail_closed_assertions_arithmetic_lifelink_and_empty_blockers() {
    let mut specs = sample_specs();
    specs.insert(
        "lifelink knight".to_owned(),
        OracleCardSpecOverlay {
            name: "Lifelink Knight".to_owned(),
            card_types: vec!["Creature".to_owned()],
            power: Some(3),
            toughness: Some(3),
            mana_value: Some(3),
            keywords: vec!["Lifelink".to_owned(), "Flying".to_owned()],
            ..OracleCardSpecOverlay::default()
        },
    );
    specs.insert(
        "reach wall".to_owned(),
        OracleCardSpecOverlay {
            name: "Reach Wall".to_owned(),
            card_types: vec!["Creature".to_owned()],
            power: Some(0),
            toughness: Some(4),
            mana_value: Some(2),
            keywords: vec!["Reach".to_owned()],
            ..OracleCardSpecOverlay::default()
        },
    );
    specs.insert(
        "modal charm".to_owned(),
        OracleCardSpecOverlay {
            name: "Modal Charm".to_owned(),
            card_types: vec!["Instant".to_owned()],
            mana_value: Some(2),
            oracle_text: "Choose one -\n* Destroy target creature.\n* Gain 2 life.".to_owned(),
            ..OracleCardSpecOverlay::default()
        },
    );

    let java = r#"
public class ReviewHonestySampleTest extends CardTestPlayerBaseWithAIHelps {
    @Test
    public void testUnmodeledSetupFailsClosedToUnsupported() {
        someUnknownSetupCall("War Totem", playerA);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 20);
    }

    @Test
    public void testUnloweredAssertionFailsClosedToUnsupported() {
        addCard(Zone.BATTLEFIELD, playerA, "Small Elf", 1);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCustomState(playerA, 1);
    }

    @Test
    public void testArithmeticLifeAndEmptyBlockersVerifyHonestly() {
        addCard(Zone.BATTLEFIELD, playerA, "Lifelink Knight", 1);
        attack(1, playerA, "Lifelink Knight");
        aiPlayStep(1, PhaseStep.DECLARE_BLOCKERS, playerB);
        checkBlockers("no blockers", 1, playerB, "");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 20 + 3);
        assertLife(playerB, 20 - 3);
    }

    @Test
    public void testBlockedLifelinkAttackerGainsFullPowerLife() {
        addCard(Zone.BATTLEFIELD, playerA, "Lifelink Knight", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Reach Wall", 1);
        attack(1, playerA, "Lifelink Knight");
        aiPlayStep(1, PhaseStep.DECLARE_BLOCKERS, playerB);
        checkBlockers("blocks knight", 1, playerB, "Reach Wall");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 20 + 3);
        assertLife(playerB, 20);
    }

    @Test
    public void testWrongArithmeticAssertionFails() {
        addCard(Zone.BATTLEFIELD, playerA, "Lifelink Knight", 1);
        attack(1, playerA, "Lifelink Knight");
        aiPlayStep(1, PhaseStep.DECLARE_BLOCKERS, playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 20 - 2);
    }

    @Test
    public void testModalAsciiModesChooseDestroyOpponent() {
        addCard(Zone.HAND, playerA, "Modal Charm", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 2);
        addCard(Zone.BATTLEFIELD, playerB, "Giant Bear", 1);
        aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Giant Bear", 0);
        assertGraveyardCount(playerA, "Modal Charm", 1);
    }
}
"#;

    let sources = vec![(
        "basic/ReviewHonestySampleTest.java".to_owned(),
        java.to_owned(),
    )];
    let report = run_ai_java_sources(&sources, &specs, specs.len(), &AiRunnerConfig::default());
    let by_name: BTreeMap<&str, AiTestOutcome> = report
        .cases
        .iter()
        .map(|c| (c.method_name.as_str(), c.outcome))
        .collect();

    assert_eq!(
        by_name["testUnmodeledSetupFailsClosedToUnsupported"],
        AiTestOutcome::Unsupported
    );
    assert_eq!(
        by_name["testUnloweredAssertionFailsClosedToUnsupported"],
        AiTestOutcome::Unsupported
    );
    assert_eq!(
        by_name["testArithmeticLifeAndEmptyBlockersVerifyHonestly"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testBlockedLifelinkAttackerGainsFullPowerLife"],
        AiTestOutcome::Pass
    );
    assert_eq!(
        by_name["testWrongArithmeticAssertionFails"],
        AiTestOutcome::Mismatch
    );
    assert_eq!(
        by_name["testModalAsciiModesChooseDestroyOpponent"],
        AiTestOutcome::Pass
    );
}
