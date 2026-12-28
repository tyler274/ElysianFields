//! G142.25 QA regression tests for `ef-mtg-scenario-dsl` covering:
//! - CR 104.4b mandatory infinite-loop detection, sliding-window eviction boundary,
//!   `LoopStateFingerprint::from_engine` sensitivity, and `AssertLoopDraw` mismatch rejection.
//! - Step/phase caps, empty-player rejection, CR 800.4a elimination, and zone conservation.
//! - Deterministic `suite_hash`, unique scenario IDs, and outcome serde round-trips.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameEngine, ManaCost,
    ObjectId, ObjectMetadata, PlayerId, SpellTiming, SummoningSickness, TargetRequirement,
    ZoneKind,
};
use ef_mtg_scenario_dsl::{
    LoopDetectionOutcome, LoopDetector, LoopStateFingerprint, MANDATORY_LOOP_RULE_REF,
    ScenarioBuilder, ScenarioCategory, ScenarioStep, find_object_zone,
    run_all_tournament_scenarios, verify_zone_conservation,
};

fn test_card(object_id: ObjectId, owner: PlayerId, name: &str) -> ObjectMetadata {
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new(format!("card_{}", object_id.0)),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some((2, 2)),
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

#[test]
fn loop_detector_eviction_boundary_and_engine_fingerprint_sensitivity() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine initializes");

    let fp_initial = LoopStateFingerprint::from_engine(&engine, 1);
    let fp_same = LoopStateFingerprint::from_engine(&engine, 1);
    let fp_diff_sig = LoopStateFingerprint::from_engine(&engine, 2);
    assert_eq!(fp_initial, fp_same);
    assert_ne!(fp_initial, fp_diff_sig);

    // Mutating zone state changes the fingerprint; returning restores equality.
    let card_id = ObjectId(77);
    engine.register_card_in_zone(test_card(card_id, p1, "Probe"), ZoneKind::Hand, Some(p1));
    let fp_with_card = LoopStateFingerprint::from_engine(&engine, 1);
    assert_ne!(fp_initial, fp_with_card);

    // Advancing phase changes phase_tag inside the fingerprint.
    let _ = engine.advance_phase();
    let fp_next_phase = LoopStateFingerprint::from_engine(&engine, 1);
    assert_ne!(fp_with_card, fp_next_phase);

    // Window size 2 detects cycle length 2, but evicts cycle length 3.
    let mut det = LoopDetector::new(2);
    assert_eq!(
        det.observe(fp_initial.clone(), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        det.observe(fp_with_card.clone(), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    // Cycle len 2 is still in window.
    assert_eq!(
        det.observe(fp_initial.clone(), true, p1),
        LoopDetectionOutcome::MandatoryInfiniteDraw {
            cycle_len: 2,
            rule_ref: MANDATORY_LOOP_RULE_REF,
        }
    );
    // Now history holds [fp_with_card, fp_initial]; inserting two distinct items evicts fp_with_card.
    assert_eq!(
        det.observe(fp_next_phase, true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        det.observe(fp_diff_sig, true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        det.observe(fp_with_card, true, p1),
        LoopDetectionOutcome::NoLoop
    );

    // Serde round-trip for all three LoopDetectionOutcome variants.
    for outcome in [
        LoopDetectionOutcome::NoLoop,
        LoopDetectionOutcome::MandatoryInfiniteDraw {
            cycle_len: 1,
            rule_ref: MANDATORY_LOOP_RULE_REF,
        },
        LoopDetectionOutcome::InterruptibleLoopAlert { active_player: p2 },
    ] {
        let json = serde_json::to_string(&outcome).expect("serialize outcome");
        let back: LoopDetectionOutcome = serde_json::from_str(&json).expect("deserialize outcome");
        assert_eq!(back, outcome);
    }
}

#[test]
fn assert_loop_draw_enforces_exact_cycle_len_and_rejects_interruptible_loops() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let fp = LoopStateFingerprint {
        phase_tag: "PrecombatMain".to_owned(),
        stack_hash: 1,
        zone_hash: 2,
        trigger_signature: 3,
    };

    // Mandatory 1-step loop passes exact cycle_len = Some(1) and wildcard None.
    let pass_outcome = ScenarioBuilder::new(
        "G142-LOOP-OK",
        "Mandatory self-loop draw",
        ScenarioCategory::LoopsAndDraws,
    )
    .with_players(vec![p1, p2])
    .step(ScenarioStep::InjectLoopStep {
        fingerprint: fp.clone(),
        is_mandatory: true,
        active_player: p1,
    })
    .step(ScenarioStep::InjectLoopStep {
        fingerprint: fp.clone(),
        is_mandatory: true,
        active_player: p1,
    })
    .assert_loop_draw(Some(1))
    .assert_loop_draw(None)
    .execute()
    .expect("executes cleanly");
    assert!(pass_outcome.passed);

    // Mismatched expected cycle length fails closed.
    let wrong_len = ScenarioBuilder::new(
        "G142-LOOP-LEN",
        "Wrong cycle length",
        ScenarioCategory::LoopsAndDraws,
    )
    .with_players(vec![p1, p2])
    .step(ScenarioStep::InjectLoopStep {
        fingerprint: fp.clone(),
        is_mandatory: true,
        active_player: p1,
    })
    .step(ScenarioStep::InjectLoopStep {
        fingerprint: fp.clone(),
        is_mandatory: true,
        active_player: p1,
    })
    .assert_loop_draw(Some(3))
    .execute()
    .expect("executes with recorded failure");
    assert!(!wrong_len.passed);
    assert!(
        wrong_len
            .failures
            .iter()
            .any(|f| f.description == "mandatory loop draw detection")
    );

    // Interruptible loop must NOT satisfy AssertLoopDraw.
    let interruptible = ScenarioBuilder::new(
        "G142-LOOP-INT",
        "Interruptible loop not a draw",
        ScenarioCategory::LoopsAndDraws,
    )
    .with_players(vec![p1, p2])
    .step(ScenarioStep::InjectLoopStep {
        fingerprint: fp.clone(),
        is_mandatory: false,
        active_player: p1,
    })
    .step(ScenarioStep::InjectLoopStep {
        fingerprint: fp,
        is_mandatory: false,
        active_player: p1,
    })
    .assert_loop_draw(None)
    .execute()
    .expect("executes with recorded failure");
    assert!(!interruptible.passed);
}

#[test]
fn scenario_builder_handles_empty_players_elimination_and_zone_conservation() {
    // Empty players list fails closed with a TurnOrder error.
    let empty_err = ScenarioBuilder::new("G142-EMPTY", "No seats", ScenarioCategory::StackPriority)
        .with_players(Vec::new())
        .execute();
    assert!(empty_err.is_err());

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let owned_perm = ObjectId(301);
    let outcome = ScenarioBuilder::new(
        "G142-ELIM",
        "Elimination removes owned permanent",
        ScenarioCategory::StackPriority,
    )
    .with_players(vec![p1, p2, p3])
    .step(ScenarioStep::RegisterCard {
        meta: test_card(owned_perm, p2, "Eliminated Bearer"),
        zone: ZoneKind::Battlefield,
        owner: None,
    })
    .step(ScenarioStep::AssertPermanentAlive {
        object_id: owned_perm,
    })
    .step(ScenarioStep::EliminatePlayer { player: p2 })
    .step(ScenarioStep::AssertPermanentDead {
        object_id: owned_perm,
    })
    .step(ScenarioStep::PassAllPriority)
    .execute()
    .expect("elimination scenario executes");
    assert!(outcome.passed);

    // Direct find_object_zone & verify_zone_conservation round-trip.
    let mut engine =
        GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("engine initializes");
    let obj = ObjectId(555);
    assert_eq!(find_object_zone(&engine, obj), None);
    engine.register_card_in_zone(test_card(obj, p1, "Single Copy"), ZoneKind::Hand, Some(p1));
    assert_eq!(
        find_object_zone(&engine, obj),
        Some((ZoneKind::Hand, Some(p1)))
    );
    assert!(verify_zone_conservation(&engine).is_empty());

    // Intra-zone duplicate ObjectId is caught by verify_zone_conservation.
    let hand_id = engine
        .state
        .game
        .zones
        .iter()
        .find_map(|(&zid, z)| (z.kind() == ZoneKind::Hand && z.owner() == Some(p1)).then_some(zid))
        .expect("p1 hand exists");
    engine
        .state
        .game
        .zones
        .get_mut(&hand_id)
        .expect("hand mut")
        .push_top(obj);
    assert_eq!(verify_zone_conservation(&engine).len(), 1);
}

#[test]
fn tournament_suite_ids_are_unique_categories_sum_exact_and_digests_repeat() {
    let r1 = run_all_tournament_scenarios(None);
    let r2 = run_all_tournament_scenarios(None);
    assert!(r1.passed);
    assert_eq!(r1.total, 40);
    assert_eq!(r1.passed_count, 40);
    assert_eq!(r1.failed_count, 0);
    assert_eq!(r1.suite_hash, r2.suite_hash);

    let mut ids = BTreeSet::new();
    for out in &r1.outcomes {
        assert!(
            ids.insert(out.id.as_str()),
            "duplicate scenario id: {}",
            out.id
        );
        assert!(out.passed, "scenario failed: {}", out.id);
        assert!(out.failures.is_empty());
    }
    assert_eq!(ids.len(), r1.total);

    let cat_sum: usize = r1.by_category.values().copied().sum();
    assert_eq!(cat_sum, r1.total);
}
