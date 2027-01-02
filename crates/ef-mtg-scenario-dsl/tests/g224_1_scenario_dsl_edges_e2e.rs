#![forbid(unsafe_code)]
//! Deterministic 32-scenario CR and invariant audit suite covering
//! `ef-mtg-scenario-dsl`: `dsl`, `loop_guard`,
//! `scenario_step_and_assertion_bounds`, `parity_harness`,
//! `conformance_harness`, `custom_fixtures`, `suite`, and
//! `tournament_scenarios`.

use std::collections::BTreeSet;

use ef_mtg_rules::stack::AsThoughCastMetadata;
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, GameEngine, ManaCost,
    ObjectId, ObjectMetadata, Phase, PlayerId, SpellTiming, StackItem, StackItemKind,
    SummoningSickness, TargetRequirement, ZoneKind,
};
use ef_mtg_scenario_dsl::conformance_harness::{
    ConformanceScenario, ConformanceStep, run_conformance_suite,
};
use ef_mtg_scenario_dsl::custom_fixtures::{FixtureScenario, FixtureStep, run_fixture_suite};
use ef_mtg_scenario_dsl::dsl::{
    ScenarioBuilder, ScenarioCategory, ScenarioStep, eliminate_player_cr_800_4a, find_object_zone,
    merge_extra_assertions,
};
use ef_mtg_scenario_dsl::loop_guard::{
    DEFAULT_LOOP_WINDOW, LoopDetectionOutcome, LoopDetector, LoopStateFingerprint,
    MANDATORY_LOOP_RULE_REF, MAX_LOOP_WINDOW, verify_zone_conservation,
};
use ef_mtg_scenario_dsl::parity_harness::{
    LondonMulliganHarness, MAX_SKIPPED_STEPS, ParityScenario, ParityStep, SkippedStepQueue,
    run_parity_suite,
};
use ef_mtg_scenario_dsl::scenario_step_and_assertion_bounds::{
    AssertionLedger, AssertionOutcome, DEFAULT_SCENARIO_STEP_CAP, MAX_SCENARIO_STEPS,
    MIN_SCENARIO_STEPS, ScenarioBoundsError, clamp_scenario_step_cap_pure,
    validate_monotonic_step_index_pure,
};
use ef_mtg_scenario_dsl::suite::run_all_tournament_scenarios;
use ef_mtg_scenario_dsl::tournament_scenarios::all_tournament_scenarios;

fn fnv1a_update(mut h: u64, s: &str) -> u64 {
    for &b in s.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= 0xff;
    h.wrapping_mul(0x0000_0100_0000_01b3)
}

fn fp(phase: &str, sig: u64) -> LoopStateFingerprint {
    LoopStateFingerprint {
        phase_tag: phase.to_owned(),
        stack_hash: sig,
        zone_hash: sig.wrapping_mul(31),
        trigger_signature: sig,
    }
}

fn sample_meta(id: u64, owner: PlayerId, name: &str) -> ObjectMetadata {
    ObjectMetadata {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(name),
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
fn g224_1_thirty_two_scenario_dsl_scenarios() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut record = |tag: &str| {
        h = fnv1a_update(h, tag);
    };

    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    // s01: ScenarioCategory::ALL and Display strings.
    assert_eq!(ScenarioCategory::ALL.len(), 6);
    for cat in ScenarioCategory::ALL {
        assert!(!cat.to_string().is_empty());
        assert_eq!(cat.to_string(), cat.as_str());
    }
    record("s01:scenario_categories");

    // s02: ScenarioBuilder basic life/zone/alive assertions pass.
    let out = ScenarioBuilder::new("T-01", "Basic", ScenarioCategory::StackPriority)
        .with_format(FormatRules::Commander)
        .with_players(vec![p1, p2])
        .cr_ref("CR 405")
        .set_life(p1, 35)
        .register_card(sample_meta(10, p1, "Bear"), ZoneKind::Battlefield, None)
        .assert_life(p1, 35)
        .assert_zone(ObjectId(10), ZoneKind::Battlefield, None)
        .assert_permanent_alive(ObjectId(10))
        .assert_permanent_dead(ObjectId(99))
        .assert_winner(None)
        .execute()
        .expect("execute");
    assert!(out.passed, "{:?}", out.failures);
    assert_eq!(out.assertions_checked, 6);
    record("s02:builder_basic_pass");

    // s03: ScenarioBuilder mismatch reporting & serde round-trip.
    let bad = ScenarioBuilder::new("T-02", "Mismatch", ScenarioCategory::CommanderRules)
        .with_players(vec![p1, p2])
        .assert_life(p1, 99)
        .execute()
        .expect("execute bad");
    assert!(!bad.passed);
    assert_eq!(bad.failures.len(), 1);
    let json = serde_json::to_string(&bad).expect("ser");
    let decoded: ef_mtg_scenario_dsl::ScenarioOutcome = serde_json::from_str(&json).expect("de");
    assert_eq!(decoded, bad);
    record("s03:builder_mismatch_serde");

    // s04: ScenarioBuilder AdvancePhase & PassAllPriority.
    let ph = ScenarioBuilder::new("T-03", "Phase", ScenarioCategory::StackPriority)
        .with_players(vec![p1, p2])
        .advance_phase(3)
        .pass_all_priority()
        .assert_winner(None)
        .execute()
        .expect("ph");
    assert!(ph.passed);
    record("s04:builder_phase_and_pass");

    // s05: ScenarioBuilder AdvancePhase overflow guard fails cleanly.
    let big_ph = ScenarioBuilder::new("T-04", "BigPhase", ScenarioCategory::LoopsAndDraws)
        .with_players(vec![p1, p2])
        .advance_phase(MAX_SCENARIO_STEPS as usize + 1)
        .execute()
        .expect("big_ph");
    assert!(!big_ph.passed);
    assert_eq!(big_ph.failures[0].description, "advance phase step cap");
    record("s05:builder_advance_phase_cap");

    // s06: ScenarioBuilder step cap enforced when script exceeds MAX_SCENARIO_STEPS.
    let mut many_steps = ScenarioBuilder::new("T-05", "TooMany", ScenarioCategory::LoopsAndDraws)
        .with_players(vec![p1, p2]);
    for _ in 0..(MAX_SCENARIO_STEPS as usize + 2) {
        many_steps = many_steps.step(ScenarioStep::SetLife {
            player: p1,
            life: 40,
        });
    }
    let capped = many_steps.execute().expect("capped");
    assert!(!capped.passed);
    assert_eq!(capped.failures[0].description, "scenario step cap");
    record("s06:builder_step_cap");

    // s07: Regression fix - eliminate_player_cr_800_4a preserves surviving stack metadata.
    let mut eng = GameEngine::new(FormatRules::Commander, vec![p1, p2, p3]).expect("eng");
    eng.state.game.stack.push_with_metadata(
        StackItem {
            id: ObjectId(50),
            kind: StackItemKind::Spell {
                object_id: ObjectId(50),
                controller: p1,
                card_def_id: CardDefId::new("FlashbackSpell"),
            },
        },
        AsThoughCastMetadata {
            source_zone: Some(ZoneKind::Graveyard),
            exile_instead_of_graveyard: true,
            used_flash_override: false,
            used_any_color_mana: true,
        },
    );
    eng.state.game.stack.push(StackItem {
        id: ObjectId(51),
        kind: StackItemKind::Spell {
            object_id: ObjectId(51),
            controller: p2,
            card_def_id: CardDefId::new("LeavingSpell"),
        },
    });
    eng.state.game.priority.grant_to_active(p2);
    eliminate_player_cr_800_4a(&mut eng, p2);
    assert_eq!(eng.state.game.stack.len(), 1);
    assert!(
        eng.state
            .game
            .stack
            .exile_instead_of_graveyard(ObjectId(50))
    );
    assert!(
        eng.state
            .game
            .stack
            .item_metadata(ObjectId(50))
            .unwrap()
            .used_any_color_mana
    );
    assert_eq!(eng.state.game.priority.holder(), Some(p1));
    record("s07:elim_preserves_stack_metadata");

    // s08: Regression fix - eliminate_player_cr_800_4a clears priority when last player leaves.
    let mut eng2 = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("eng2");
    eng2.state.game.priority.grant_to_active(p1);
    eliminate_player_cr_800_4a(&mut eng2, p1);
    assert_eq!(eng2.state.game.priority.holder(), Some(p2));
    eliminate_player_cr_800_4a(&mut eng2, p2);
    assert_eq!(eng2.state.game.priority.holder(), None);
    record("s08:elim_clears_empty_priority");

    // s09: find_object_zone & verify_zone_conservation detect clean vs duplicate ObjectIds.
    let mut eng3 = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("eng3");
    eng3.register_card_in_zone(sample_meta(77, p1, "Sol"), ZoneKind::Battlefield, None);
    assert_eq!(
        find_object_zone(&eng3, ObjectId(77)),
        Some((ZoneKind::Battlefield, None))
    );
    assert!(verify_zone_conservation(&eng3).is_empty());
    // Inject duplicate ObjectId across zones.
    for z in eng3.state.game.zones.values_mut() {
        if z.kind() == ZoneKind::Exile {
            z.push_top(ObjectId(77));
            break;
        }
    }
    assert_eq!(verify_zone_conservation(&eng3).len(), 1);
    record("s09:zone_conservation_dup");

    // s10: merge_extra_assertions folds extra counts/failures and updates digest.
    let merged = merge_extra_assertions(
        out.clone(),
        1,
        vec![ef_mtg_scenario_dsl::ScenarioAssertionFailure {
            step_index: 99,
            description: "extra".to_owned(),
            expected: "ok".to_owned(),
            actual: "fail".to_owned(),
        }],
    );
    assert!(!merged.passed);
    assert_eq!(merged.assertions_checked, out.assertions_checked + 1);
    assert_ne!(merged.digest, out.digest);
    record("s10:merge_extra_assertions");

    // s11: LoopDetector window clamping to [2, MAX_LOOP_WINDOW].
    assert_eq!(LoopDetector::new(0).max_window(), 2);
    assert_eq!(LoopDetector::new(usize::MAX).max_window(), MAX_LOOP_WINDOW);
    assert_eq!(LoopDetector::default().max_window(), DEFAULT_LOOP_WINDOW);
    record("s11:loop_window_clamping");

    // s12: LoopDetector CR 104.4b mandatory cycle detection & exact cycle length.
    let mut det = LoopDetector::new(8);
    assert_eq!(
        det.observe(fp("Upkeep", 1), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        det.observe(fp("Draw", 2), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        det.observe(fp("Upkeep", 1), true, p1),
        LoopDetectionOutcome::MandatoryInfiniteDraw {
            cycle_len: 2,
            rule_ref: MANDATORY_LOOP_RULE_REF,
        }
    );
    record("s12:loop_mandatory_draw");

    // s13: LoopDetector interruptible loop alert & reset.
    let intr = det.observe(fp("Draw", 2), false, p2);
    assert_eq!(
        intr,
        LoopDetectionOutcome::InterruptibleLoopAlert { active_player: p2 }
    );
    det.reset();
    assert_eq!(det.history_len(), 0);
    assert_eq!(
        det.observe(fp("Draw", 2), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    record("s13:loop_interruptible_reset");

    // s14: LoopDetectionOutcome serde round-trip & rejects bogus rule_ref.
    let draw_ev = LoopDetectionOutcome::MandatoryInfiniteDraw {
        cycle_len: 3,
        rule_ref: MANDATORY_LOOP_RULE_REF,
    };
    let draw_json = serde_json::to_string(&draw_ev).expect("ser loop");
    let draw_de: LoopDetectionOutcome = serde_json::from_str(&draw_json).expect("de loop");
    assert_eq!(draw_de, draw_ev);
    let bad_json = r#"{"kind":"mandatory_infinite_draw","cycle_len":2,"rule_ref":"CR 999.9"}"#;
    assert!(serde_json::from_str::<LoopDetectionOutcome>(bad_json).is_err());
    record("s14:loop_outcome_serde");

    // s15: LoopStateFingerprint::from_engine deterministic equality.
    let eng_fp = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("eng_fp");
    assert_eq!(
        LoopStateFingerprint::from_engine(&eng_fp, 42),
        LoopStateFingerprint::from_engine(&eng_fp, 42)
    );
    assert_ne!(
        LoopStateFingerprint::from_engine(&eng_fp, 42),
        LoopStateFingerprint::from_engine(&eng_fp, 43)
    );
    record("s15:loop_fingerprint_det");

    // s16: ScenarioBuilder InjectLoopStep + AssertLoopDraw end-to-end.
    let ld_out = ScenarioBuilder::new("T-06", "LoopDraw", ScenarioCategory::LoopsAndDraws)
        .with_players(vec![p1, p2])
        .inject_loop_step(fp("Main", 7), true, p1)
        .inject_loop_step(fp("Main", 7), true, p1)
        .assert_loop_draw(Some(1))
        .execute()
        .expect("ld_out");
    assert!(ld_out.passed);
    record("s16:builder_loop_draw_e2e");

    // s17: clamp_scenario_step_cap_pure boundaries.
    assert_eq!(clamp_scenario_step_cap_pure(0), MIN_SCENARIO_STEPS);
    assert_eq!(clamp_scenario_step_cap_pure(u32::MAX), MAX_SCENARIO_STEPS);
    assert_eq!(
        clamp_scenario_step_cap_pure(DEFAULT_SCENARIO_STEP_CAP),
        DEFAULT_SCENARIO_STEP_CAP
    );
    record("s17:step_cap_clamp");

    // s18: validate_monotonic_step_index_pure ok, exhausted, non-monotonic.
    assert_eq!(validate_monotonic_step_index_pure(None, 0, 10), Ok(0));
    assert_eq!(validate_monotonic_step_index_pure(Some(2), 5, 10), Ok(5));
    assert_eq!(
        validate_monotonic_step_index_pure(Some(5), 5, 10),
        Err(ScenarioBoundsError::NonMonotonicStepIndex {
            prev: 5,
            candidate: 5,
        })
    );
    assert_eq!(
        validate_monotonic_step_index_pure(Some(2), 10, 10),
        Err(ScenarioBoundsError::StepCapExhausted {
            step_index: 10,
            cap: 10,
        })
    );
    record("s18:monotonic_step_index");

    // s19: AssertionLedger conservation, mismatch, and u32::MAX overflow guard.
    let mut led = AssertionLedger::default();
    led = led.record_checked(AssertionOutcome::Passed).expect("p");
    led = led.record_checked(AssertionOutcome::Failed).expect("f");
    assert_eq!(led.validate_conservation(), Ok(2));
    let bad_led = AssertionLedger {
        passed: 1,
        failed: 1,
        executed: 3,
    };
    assert!(matches!(
        bad_led.validate_conservation(),
        Err(ScenarioBoundsError::AssertionCountMismatch { .. })
    ));
    let max_led = AssertionLedger {
        passed: u32::MAX,
        failed: 0,
        executed: u32::MAX,
    };
    assert_eq!(
        max_led.record_checked(AssertionOutcome::Passed),
        Err(ScenarioBoundsError::CounterOverflow)
    );
    record("s19:assertion_ledger");

    // s20: SkippedStepQueue CR 614.10a finite & permanent skips + cap.
    let mut sq = SkippedStepQueue::new();
    assert!(!sq.schedule_skip(
        p1,
        Phase::Beginning(ef_mtg_rules::BeginningStep::Draw),
        Some(0)
    ));
    assert!(sq.schedule_skip(
        p1,
        Phase::Beginning(ef_mtg_rules::BeginningStep::Draw),
        Some(2)
    ));
    assert!(sq.should_skip_step(p1, Phase::Beginning(ef_mtg_rules::BeginningStep::Draw)));
    assert!(sq.should_skip_step(p1, Phase::Beginning(ef_mtg_rules::BeginningStep::Draw)));
    assert!(!sq.should_skip_step(p1, Phase::Beginning(ef_mtg_rules::BeginningStep::Draw)));
    for _ in 0..MAX_SKIPPED_STEPS {
        assert!(sq.schedule_skip(
            p2,
            Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers),
            None
        ));
    }
    assert!(!sq.schedule_skip(p2, Phase::PrecombatMain, None));
    record("s20:skipped_step_queue_cap");

    // s21: SkippedStepQueue advance_to_next_unskipped skips & detects turn wrap.
    let mut sq2 = SkippedStepQueue::new();
    assert!(sq2.schedule_skip(
        p1,
        Phase::Beginning(ef_mtg_rules::BeginningStep::Untap),
        Some(1)
    ));
    let (next_ph, wrapped, skipped) =
        sq2.advance_to_next_unskipped(Phase::Ending(ef_mtg_rules::EndingStep::Cleanup), p1);
    assert!(wrapped);
    assert_eq!(
        skipped,
        vec![Phase::Beginning(ef_mtg_rules::BeginningStep::Untap)]
    );
    assert_eq!(
        next_ph,
        Phase::Beginning(ef_mtg_rules::BeginningStep::Upkeep)
    );
    record("s21:skipped_step_wrap");

    // s22: LondonMulliganHarness deterministic shuffle, free first mulligan, keep/bottom.
    let deck: Vec<String> = (0..12).map(|i| format!("Card{i}")).collect();
    let mut lm_a = LondonMulliganHarness::new(deck.clone(), 99, true);
    let mut lm_b = LondonMulliganHarness::new(deck, 99, true);
    assert_eq!(lm_a.hand(), lm_b.hand());
    assert_eq!(lm_a.hand().len(), 7);
    lm_a.take_mulligan().expect("free mull");
    assert_eq!(lm_a.mulligans_taken(), 1);
    assert_eq!(lm_a.bottom_required(), 0);
    lm_a.take_mulligan().expect("second mull");
    assert_eq!(lm_a.bottom_required(), 1);
    assert!(lm_a.keep_and_bottom(0).is_err());
    lm_a.keep_and_bottom(1).expect("keep 1 bottom");
    assert_eq!(lm_a.hand().len(), 6);
    assert_eq!(lm_a.library().len(), 6);
    assert!(lm_a.take_mulligan().is_err());
    let _ = &mut lm_b;
    record("s22:london_mulligan_free");

    // s23: LondonMulliganHarness non-free mulligan past zero cards rejects cleanly.
    let tiny: Vec<String> = vec!["A".to_owned(), "B".to_owned()];
    let mut lm_tiny = LondonMulliganHarness::new(tiny, 1, false);
    assert!(lm_tiny.take_mulligan().is_ok());
    assert!(lm_tiny.take_mulligan().is_ok());
    assert!(lm_tiny.take_mulligan().is_err());
    record("s23:london_mulligan_bound");

    // s24: Conformance harness minimal scenario passes deterministically.
    let conf_sc = ConformanceScenario {
        id: "C-01".to_owned(),
        name: "MillCheck".to_owned(),
        format: FormatRules::Standard,
        players: vec![p1, p2],
        steps: vec![
            ConformanceStep::AddCard {
                player: p2,
                zone: ZoneKind::Library,
                name: "TopCard".to_owned(),
                is_creature: false,
                power_toughness: None,
                oracle_text: String::new(),
                tapped: false,
            },
            ConformanceStep::CastSpellWithIr {
                controller: p1,
                target_player: Some(p2),
                target_permanent_name: None,
                oracle_text: "Mill 1 cards.".to_owned(),
            },
            ConformanceStep::AssertZoneCount {
                player: p2,
                zone: ZoneKind::Graveyard,
                expected: 1,
            },
        ],
    };
    let c_sum = run_conformance_suite(&[conf_sc]);
    assert_eq!(c_sum.passed_scenarios, 1);
    assert_eq!(c_sum.failed_scenarios, 0);
    assert_ne!(c_sum.suite_digest, 0);
    record("s24:conformance_suite");

    // s25: Fixture harness minimal scenario passes deterministically.
    let fix_sc = FixtureScenario {
        id: "F-01".to_owned(),
        name: "CustomDamage".to_owned(),
        format: FormatRules::Standard,
        players: vec![p1, p2],
        seed: 7,
        steps: vec![
            FixtureStep::CustomTargetDamage {
                controller: p1,
                target_player: p2,
                amount: 4,
            },
            FixtureStep::AssertLife {
                player: p2,
                expected: 16,
            },
        ],
    };
    let f_sum = run_fixture_suite(&[fix_sc]);
    assert_eq!(f_sum.passed_scenarios, 1);
    assert_eq!(f_sum.failed_scenarios, 0);
    assert_ne!(f_sum.suite_digest, 0);
    record("s25:fixture_suite");

    // s26: Parity harness minimal scenario passes deterministically.
    let par_sc = ParityScenario {
        id: "P-01".to_owned(),
        category: "zones".to_owned(),
        name: "AddCard".to_owned(),
        format: FormatRules::Commander,
        players: vec![p1, p2],
        steps: vec![
            ParityStep::AddCard {
                player: p1,
                zone: ZoneKind::Battlefield,
                name: "Bear".to_owned(),
                is_creature: true,
                power_toughness: Some((2, 2)),
                tapped: false,
                is_legendary: false,
            },
            ParityStep::AssertLife {
                player: p1,
                expected: 40,
            },
        ],
    };
    let p_sum = run_parity_suite(&[par_sc]);
    assert_eq!(p_sum.passed_scenarios, 1);
    assert_eq!(p_sum.failed_scenarios, 0);
    assert_ne!(p_sum.suite_digest, 0);
    record("s26:parity_suite");

    // s27: All 40 tournament scenarios run and pass with deterministic suite_hash.
    assert_eq!(all_tournament_scenarios().len(), 40);
    let rep1 = run_all_tournament_scenarios(None);
    let rep2 = run_all_tournament_scenarios(None);
    assert!(rep1.passed);
    assert_eq!(rep1.total, 40);
    assert_eq!(rep1.failed_count, 0);
    assert_eq!(rep1.suite_hash, rep2.suite_hash);
    record("s27:tournament_40_pass");

    // s28: Category filter returns non-empty subset covering each category.
    let mut filtered_total = 0usize;
    for cat in ScenarioCategory::ALL {
        let sub = run_all_tournament_scenarios(Some(cat));
        assert!(sub.passed);
        assert!(sub.total > 0);
        filtered_total += sub.total;
    }
    assert_eq!(filtered_total, 40);
    record("s28:tournament_category_filter");

    // s29: Tournament report covers all 6 categories in by_category map.
    assert_eq!(rep1.by_category.len(), 6);
    assert_eq!(rep1.by_category.values().sum::<usize>(), 40);
    record("s29:tournament_by_category");

    // s30: LoopDetector evicts oldest entries cleanly when exceeding window capacity.
    let mut evict = LoopDetector::new(2);
    assert_eq!(
        evict.observe(fp("A", 1), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        evict.observe(fp("B", 2), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(
        evict.observe(fp("C", 3), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    assert_eq!(evict.history_len(), 2);
    // "A" was evicted so repeating it must report NoLoop.
    assert_eq!(
        evict.observe(fp("A", 1), true, p1),
        LoopDetectionOutcome::NoLoop
    );
    record("s30:loop_eviction");

    // s31: ScenarioBuilder AssertCommanderDamage detects mismatch cleanly.
    let cd_bad = ScenarioBuilder::new("T-07", "CmdDmg", ScenarioCategory::CommanderRules)
        .with_players(vec![p1, p2])
        .assert_commander_damage(p2, ObjectId(5), 21)
        .execute()
        .expect("cd_bad");
    assert!(!cd_bad.passed);
    assert_eq!(cd_bad.failures.len(), 1);
    record("s31:builder_commander_damage");

    // s32: ScenarioBuilder single-zone conservation check catches injected duplicate.
    let mut dup_eng = GameEngine::new(FormatRules::Commander, vec![p1, p2]).expect("dup_eng");
    let mut dup_det = LoopDetector::default();
    dup_eng.register_card_in_zone(sample_meta(88, p1, "Relic"), ZoneKind::Battlefield, None);
    for z in dup_eng.state.game.zones.values_mut() {
        if z.kind() == ZoneKind::Graveyard && z.owner() == Some(p1) {
            z.push_top(ObjectId(88));
            break;
        }
    }
    let dup_out = ScenarioBuilder::new("T-08", "DupObj", ScenarioCategory::StackPriority)
        .with_players(vec![p1, p2])
        .execute_with_engine(&mut dup_eng, &mut dup_det)
        .expect("dup_out");
    assert!(!dup_out.passed);
    assert!(
        dup_out
            .failures
            .iter()
            .any(|f| f.description == "ObjectId single-zone conservation")
    );
    record("s32:builder_conservation_fail");

    println!("G224_1_DIGEST=0x{h:016x} SCENARIOS=32");
    assert_eq!(h, 0x2ed5_4276_40a2_7258);
}
