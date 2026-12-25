//! Integration tests for `ef-mtg-scenario-dsl`:
//! - All 40 tournament & judge scenarios (`TS-01`..`TS-40`) pass.
//! - Category filtering across all 6 `ScenarioCategory` groups.
//! - `LoopDetector` mandatory CR 104.4b cycle draw vs interruptible alert + reset.
//! - `verify_zone_conservation` clean pass & intra-/cross-zone duplicate `ObjectId` detection.
//! - Deterministic `suite_hash` repeatability and `serde_json` round-trip.

use std::collections::BTreeSet;

use ef_mtg_rules::{FormatRules, GameEngine, ObjectId, PlayerId};
use ef_mtg_scenario_dsl::{
    LoopDetectionOutcome, LoopDetector, LoopStateFingerprint, MANDATORY_LOOP_RULE_REF,
    ScenarioBuilder, ScenarioCategory, run_all_tournament_scenarios, verify_zone_conservation,
};

#[test]
fn all_40_tournament_scenarios_pass() {
    let report = run_all_tournament_scenarios(None);
    assert_eq!(report.total, 40, "expected 40 scenarios");
    for outcome in &report.outcomes {
        assert!(
            outcome.passed,
            "scenario {} ({}) failed: {:?}",
            outcome.id, outcome.name, outcome.failures
        );
        assert!(
            outcome.assertions_checked >= 1,
            "scenario {} checked zero assertions",
            outcome.id
        );
    }
    assert_eq!(report.passed_count, 40);
    assert_eq!(report.failed_count, 0);
    assert!(report.passed);

    let unique_ids: BTreeSet<&str> = report.outcomes.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(unique_ids.len(), 40, "scenario IDs must be unique");
    for idx in 1..=40 {
        let expected_id = format!("TS-{idx:02}");
        assert!(
            unique_ids.contains(expected_id.as_str()),
            "missing scenario {expected_id}"
        );
    }

    assert_eq!(
        report.by_category.get(&ScenarioCategory::StackPriority),
        Some(&7)
    );
    assert_eq!(
        report.by_category.get(&ScenarioCategory::LayersAndDeps),
        Some(&7)
    );
    assert_eq!(
        report.by_category.get(&ScenarioCategory::ReplacementChains),
        Some(&7)
    );
    assert_eq!(
        report.by_category.get(&ScenarioCategory::LoopsAndDraws),
        Some(&6)
    );
    assert_eq!(
        report.by_category.get(&ScenarioCategory::CommanderRules),
        Some(&7)
    );
    assert_eq!(
        report
            .by_category
            .get(&ScenarioCategory::MultiplayerElimination),
        Some(&6)
    );
}

#[test]
fn category_filters_select_exact_subsets() {
    let expected_counts = [
        (ScenarioCategory::StackPriority, 7usize),
        (ScenarioCategory::LayersAndDeps, 7),
        (ScenarioCategory::ReplacementChains, 7),
        (ScenarioCategory::LoopsAndDraws, 6),
        (ScenarioCategory::CommanderRules, 7),
        (ScenarioCategory::MultiplayerElimination, 6),
    ];
    for (category, expected) in expected_counts {
        let filtered = run_all_tournament_scenarios(Some(category));
        assert!(filtered.passed, "filter {category:?} failed");
        assert_eq!(filtered.total, expected, "filter {category:?} total");
        assert_eq!(filtered.passed_count, expected);
        assert_eq!(filtered.failed_count, 0);
        assert!(filtered.outcomes.iter().all(|o| o.category == category));
    }
}

#[test]
fn loop_detector_catches_mandatory_cycles_and_interruptible_breaks() {
    let p1 = PlayerId(1);
    let fp_a = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 11,
        zone_hash: 22,
        trigger_signature: 1,
    };
    let fp_b = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 12,
        zone_hash: 22,
        trigger_signature: 2,
    };

    // Mandatory cycle of length 2 -> CR 104.4b draw.
    let mut mandatory = LoopDetector::new(8);
    assert_eq!(
        mandatory.observe(fp_a.clone(), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        mandatory.observe(fp_b.clone(), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        mandatory.observe(fp_a.clone(), true, p1),
        LoopDetectionOutcome::MandatoryInfiniteDraw {
            cycle_len: 2,
            rule_ref: MANDATORY_LOOP_RULE_REF,
        }
    );

    // Interruptible cycle -> alert active player; reset breaks the loop.
    let mut interruptible = LoopDetector::new(8);
    assert_eq!(
        interruptible.observe(fp_a.clone(), false, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        interruptible.observe(fp_b, false, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        interruptible.observe(fp_a.clone(), false, p1),
        LoopDetectionOutcome::InterruptibleLoopAlert { active_player: p1 }
    );
    interruptible.reset();
    assert_eq!(interruptible.history_len(), 0);
    assert_eq!(
        interruptible.observe(fp_a, false, p1),
        LoopDetectionOutcome::NoLoop
    );

    // Bounded window evicts oldest entry.
    let mut bounded = LoopDetector::new(2);
    let fp_c = LoopStateFingerprint {
        phase_tag: "Upkeep".to_owned(),
        stack_hash: 13,
        zone_hash: 22,
        trigger_signature: 3,
    };
    let fp_d = LoopStateFingerprint {
        phase_tag: "Draw".to_owned(),
        stack_hash: 14,
        zone_hash: 22,
        trigger_signature: 4,
    };
    let _ = bounded.observe(fp_c.clone(), true, p1);
    let _ = bounded.observe(fp_d, true, p1);
    let fp_e = LoopStateFingerprint {
        phase_tag: "End".to_owned(),
        stack_hash: 15,
        zone_hash: 22,
        trigger_signature: 5,
    };
    let _ = bounded.observe(fp_e, true, p1);
    assert_eq!(bounded.history_len(), 2);
    assert_eq!(
        bounded.observe(fp_c, true, p1),
        LoopDetectionOutcome::NoLoop
    );
}

#[test]
fn zone_conservation_passes_clean_and_catches_duplicates() {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = GameEngine::new(FormatRules::Standard, vec![p1, p2]).expect("engine");
    let zone_ids: Vec<_> = engine.state.game.zones.keys().copied().collect();

    // Clean state passes.
    engine
        .state
        .game
        .zones
        .get_mut(&zone_ids[0])
        .expect("z0")
        .push_top(ObjectId(10));
    engine
        .state
        .game
        .zones
        .get_mut(&zone_ids[1])
        .expect("z1")
        .push_top(ObjectId(20));
    assert!(verify_zone_conservation(&engine).is_empty());

    // Cross-zone duplicate detected.
    engine
        .state
        .game
        .zones
        .get_mut(&zone_ids[1])
        .expect("z1")
        .push_top(ObjectId(10));
    let cross_violations = verify_zone_conservation(&engine);
    assert_eq!(cross_violations.len(), 1);
    assert!(cross_violations[0].contains("obj#10"));

    // Intra-zone duplicate also detected.
    engine
        .state
        .game
        .zones
        .get_mut(&zone_ids[0])
        .expect("z0")
        .push_top(ObjectId(30));
    engine
        .state
        .game
        .zones
        .get_mut(&zone_ids[0])
        .expect("z0")
        .push_top(ObjectId(30));
    let both_violations = verify_zone_conservation(&engine);
    assert_eq!(both_violations.len(), 2);
}

#[test]
fn suite_hash_repeatable_and_serde_json_round_trip() {
    let first = run_all_tournament_scenarios(None);
    let second = run_all_tournament_scenarios(None);
    assert_eq!(first.suite_hash, second.suite_hash);
    assert_eq!(first, second);

    let json = serde_json::to_string(&first).expect("serialize report");
    let decoded: ef_mtg_scenario_dsl::TournamentScenarioSuiteReport =
        serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(decoded, first);

    let builder = ScenarioBuilder::new("CUSTOM-1", "Smoke", ScenarioCategory::StackPriority)
        .cr_ref("CR 117.3")
        .set_life(PlayerId(1), 35)
        .assert_life(PlayerId(1), 35);
    let builder_json = serde_json::to_string(&builder).expect("serialize builder");
    let builder_back: ScenarioBuilder =
        serde_json::from_str(&builder_json).expect("deserialize builder");
    assert_eq!(builder_back, builder);
    assert!(builder_back.execute().expect("execute custom").passed);

    let outcome_json = serde_json::to_string(&LoopDetectionOutcome::MandatoryInfiniteDraw {
        cycle_len: 3,
        rule_ref: MANDATORY_LOOP_RULE_REF,
    })
    .expect("serialize loop outcome");
    let outcome_back: LoopDetectionOutcome =
        serde_json::from_str(&outcome_json).expect("deserialize loop outcome");
    assert_eq!(
        outcome_back,
        LoopDetectionOutcome::MandatoryInfiniteDraw {
            cycle_len: 3,
            rule_ref: MANDATORY_LOOP_RULE_REF,
        }
    );
}
