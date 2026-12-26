//! Integration tests for `ef-commander-chaos-simulator`.

use std::time::Instant;

use ef_commander_chaos_simulator::{
    ActiveGoad, ChaosScenario, ChaosSimConfig, ChaosSimError, CommanderChaosSimReport,
    DEFAULT_MAX_LOOP_STEPS, DEFAULT_MAX_SUBGAME_DEPTH, DEFAULT_TOTAL_PODS, EliminationCause,
    EliminationRecord, InvariantKind, PodOutcomeKind, StackItem, check_pod_invariants,
    init_pod_state, run_chaos_simulation, run_commander_chaos_sim_showcase,
    run_commander_chaos_sim_showcase_json, select_pod_format, simulate_chaos_pod,
    valid_goad_attack_targets,
};
use ef_mtg_full_rules_audit::{LoopGuardOutcome, evaluate_mandatory_loop_guard};
use ef_mtg_subgames::{SubgameLossPenalty, compute_life_loss};
use ef_mtg_tournament::{TournamentFormat, format_spec};

#[test]
fn thousand_pod_chaos_run_passes_all_invariants_under_5s_debug() -> Result<(), ChaosSimError> {
    let config = ChaosSimConfig::default();
    assert_eq!(config.total_pods, DEFAULT_TOTAL_PODS);

    let start = Instant::now();
    let metrics = run_chaos_simulation(&config)?;
    let elapsed = start.elapsed();

    eprintln!(
        "1,000-pod chaos simulation completed in {:.2} ms (digest={:#018x})",
        elapsed.as_secs_f64() * 1000.0,
        metrics.batch_digest
    );

    assert!(
        elapsed.as_secs_f64() < 5.0,
        "1,000-pod debug run exceeded 5s budget: {:.2}s",
        elapsed.as_secs_f64()
    );
    assert_eq!(metrics.total_pods, 1_000);
    assert_eq!(metrics.invariants.pods_checked, 1_000);
    assert!(metrics.invariants.is_clean());
    assert_eq!(metrics.invariants.total_violations, 0);
    assert_eq!(metrics.by_scenario.len(), ChaosScenario::ALL.len());
    assert!(metrics.winner_pods > 0);
    assert!(metrics.simultaneous_draw_pods > 0);
    assert!(metrics.mandatory_loop_draw_pods > 0);
    assert!(metrics.total_commander_damage_kills > 0);
    assert!(metrics.total_simultaneous_elim_events > 0);
    assert!(metrics.total_commander_casts > 0);
    assert!(metrics.max_commander_tax_observed >= 2);
    assert!(metrics.total_monarch_swings > 0);
    assert!(metrics.total_goad_applications > 0);
    assert!(metrics.total_undercity_advances > 0);
    assert!(metrics.total_subgame_cap_rejections > 0);
    assert!(metrics.total_optional_loop_escapes > 0);
    Ok(())
}

#[test]
fn pod_format_mix_covers_4p_5p_6p_matching_tournament_specs() -> Result<(), ChaosSimError> {
    let config = ChaosSimConfig {
        total_pods: 200,
        ..ChaosSimConfig::default()
    };
    let metrics = run_chaos_simulation(&config)?;
    assert_eq!(metrics.pods_4p, 120);
    assert_eq!(metrics.pods_5p, 50);
    assert_eq!(metrics.pods_6p, 30);
    assert_eq!(metrics.pods_4p + metrics.pods_5p + metrics.pods_6p, 200);

    let s4 = init_pod_state(0, TournamentFormat::Commander4p);
    let s5 = init_pod_state(12, TournamentFormat::Commander5pStar);
    let s6 = init_pod_state(17, TournamentFormat::Commander6pGrandMelee);
    assert_eq!(
        s4.seats.len(),
        format_spec(TournamentFormat::Commander4p).seat_count
    );
    assert_eq!(
        s5.seats.len(),
        format_spec(TournamentFormat::Commander5pStar).seat_count
    );
    assert_eq!(
        s6.seats.len(),
        format_spec(TournamentFormat::Commander6pGrandMelee).seat_count
    );
    assert_eq!(s4.commander_damage_threshold, 21);
    assert_eq!(s5.commander_damage_threshold, 21);
    assert_eq!(s6.range_of_influence, Some(1));
    assert_eq!(select_pod_format(0), TournamentFormat::Commander4p);
    assert_eq!(select_pod_format(12), TournamentFormat::Commander5pStar);
    assert_eq!(
        select_pod_format(17),
        TournamentFormat::Commander6pGrandMelee
    );
    Ok(())
}

#[test]
fn mandatory_loop_draw_cap_triggers_cr104_4b_draw() {
    let config = ChaosSimConfig::default();
    let (state, result) = simulate_chaos_pod(
        0,
        0xDEAD_BEEF,
        TournamentFormat::Commander4p,
        ChaosScenario::MandatoryLoopDraw,
        &config,
    );
    assert_eq!(result.outcome, PodOutcomeKind::MandatoryLoopDraw);
    assert_eq!(result.winner_player_id, None);
    assert!(result.loop_steps_executed <= DEFAULT_MAX_LOOP_STEPS);
    assert!(check_pod_invariants(&state, &result, &config).is_empty());
}

#[test]
fn optional_loop_exit_distinguished_from_mandatory_draw() {
    let out = evaluate_mandatory_loop_guard(&[1, 2, 3, 2], true, 32);
    assert_eq!(
        out,
        LoopGuardOutcome::OptionalExitAvailable {
            cycle_start: 1,
            repeat_at: 3
        }
    );
}

#[test]
fn loop_step_cap_halts_non_repeating_trace() {
    let out = evaluate_mandatory_loop_guard(&[10, 20, 30, 40, 50], false, 3);
    assert_eq!(out, LoopGuardOutcome::StepCapExceeded { max_steps: 3 });
}

#[test]
fn simultaneous_elimination_handles_all_out_draw_and_multi_kill() {
    let config = ChaosSimConfig::default();
    // Even seed triggers simultaneous all-out lethal drain.
    let (s_draw, r_draw) = simulate_chaos_pod(
        1,
        2026,
        TournamentFormat::Commander5pStar,
        ChaosScenario::SimultaneousElimination,
        &config,
    );
    assert_eq!(r_draw.outcome, PodOutcomeKind::SimultaneousDraw);
    assert_eq!(r_draw.winner_player_id, None);
    assert_eq!(r_draw.eliminations.len(), 5);
    assert!(r_draw.simultaneous_elim_events >= 1);
    assert!(
        r_draw
            .eliminations
            .iter()
            .all(|e| e.cause == EliminationCause::SimultaneousDrain)
    );
    assert!(check_pod_invariants(&s_draw, &r_draw, &config).is_empty());

    // Odd seed leaves one surviving winner after simultaneous multi-kill.
    let (s_win, r_win) = simulate_chaos_pod(
        2,
        2027,
        TournamentFormat::Commander6pGrandMelee,
        ChaosScenario::SimultaneousElimination,
        &config,
    );
    assert_eq!(r_win.outcome, PodOutcomeKind::WinnerDecided);
    assert!(r_win.winner_player_id.is_some());
    assert_eq!(r_win.eliminations.len(), 5);
    assert!(r_win.simultaneous_elim_events >= 1);
    assert!(check_pod_invariants(&s_win, &r_win, &config).is_empty());
}

#[test]
fn commander_damage_21_lethal_eliminates_seat() {
    let config = ChaosSimConfig::default();
    let (state, result) = simulate_chaos_pod(
        3,
        0xCAFE_BABE,
        TournamentFormat::Commander4p,
        ChaosScenario::CommanderDamageLethal,
        &config,
    );
    assert!(result.commander_damage_kills > 0);
    assert!(
        result
            .eliminations
            .iter()
            .any(|rec| { matches!(rec.cause, EliminationCause::LethalCommanderDamage { .. }) })
    );
    assert!(check_pod_invariants(&state, &result, &config).is_empty());
}

#[test]
fn commander_tax_drift_stays_exact_multiple_of_two() {
    let config = ChaosSimConfig::default();
    let (state, result) = simulate_chaos_pod(
        4,
        0x1234_5678,
        TournamentFormat::Commander4p,
        ChaosScenario::CommanderTaxDrift,
        &config,
    );
    assert!(result.commander_casts_observed > 0);
    assert_eq!(result.max_commander_tax % 2, 0);
    for seat in &state.seats {
        assert_eq!(seat.commander_tax, seat.command_zone_casts * 2);
    }
    assert!(check_pod_invariants(&state, &result, &config).is_empty());
}

#[test]
fn politics_monarch_goad_and_undercity_constraints_hold() {
    let config = ChaosSimConfig::default();
    let (state, result) = simulate_chaos_pod(
        5,
        0xABCD_EF01,
        TournamentFormat::Commander5pStar,
        ChaosScenario::PoliticsMonarchGoad,
        &config,
    );
    assert!(result.monarch_swings > 0);
    assert!(result.goad_applications > 0);
    assert!(result.undercity_advances > 0);
    assert!(check_pod_invariants(&state, &result, &config).is_empty());

    // Direct Goad targeting filter & fallback check on a fresh 4p pod.
    let mut goad_state = init_pod_state(9, TournamentFormat::Commander4p);
    let creature = goad_state.seats[0].battlefield[0];
    goad_state.goads.push(ActiveGoad {
        creature_id: creature,
        goaded_by: 2,
        expires_before_player: 2,
    });
    assert_eq!(
        valid_goad_attack_targets(&goad_state, 1, creature),
        vec![3, 4]
    );

    // When all remaining opponents have goaded the creature, fall back to allowing them.
    goad_state.goads.push(ActiveGoad {
        creature_id: creature,
        goaded_by: 3,
        expires_before_player: 3,
    });
    goad_state.goads.push(ActiveGoad {
        creature_id: creature,
        goaded_by: 4,
        expires_before_player: 4,
    });
    assert_eq!(
        valid_goad_attack_targets(&goad_state, 1, creature),
        vec![2, 3, 4]
    );
}

#[test]
fn recursive_subgame_depth_cap_and_penalties_enforced() {
    let config = ChaosSimConfig::default();
    let (state, result) = simulate_chaos_pod(
        6,
        0x9999_0001,
        TournamentFormat::Commander4p,
        ChaosScenario::RecursiveSubgameCap,
        &config,
    );
    assert_eq!(result.max_subgame_depth_reached, DEFAULT_MAX_SUBGAME_DEPTH);
    assert!(result.subgame_cap_rejections >= 1);
    assert_eq!(state.active_subgame_depth, 0);
    assert!(result.optional_loop_escape_seen);
    assert_eq!(
        compute_life_loss(19, SubgameLossPenalty::HalveLifeRoundedUp),
        10
    );
    assert_eq!(
        compute_life_loss(40, SubgameLossPenalty::FixedLifeLoss(5)),
        5
    );
    assert_eq!(compute_life_loss(40, SubgameLossPenalty::None), 0);
    assert!(check_pod_invariants(&state, &result, &config).is_empty());
}

#[test]
fn invariant_checker_catches_card_loss() {
    let config = ChaosSimConfig::default();
    let (mut state, result) = simulate_chaos_pod(
        7,
        777,
        TournamentFormat::Commander4p,
        ChaosScenario::CommanderTaxDrift,
        &config,
    );
    let removed = state.seats[0]
        .departed_exile
        .pop()
        .or_else(|| state.seats[0].library.pop());
    assert!(removed.is_some());
    let violations = check_pod_invariants(&state, &result, &config);
    assert!(violations.iter().any(|v| v.kind == InvariantKind::CardLoss));
}

#[test]
fn invariant_checker_catches_card_duplication() {
    let config = ChaosSimConfig::default();
    let (mut state, result) = simulate_chaos_pod(
        8,
        888,
        TournamentFormat::Commander4p,
        ChaosScenario::CommanderTaxDrift,
        &config,
    );
    let existing = state.seats[0]
        .command_zone
        .first()
        .copied()
        .or_else(|| state.seats[0].departed_exile.first().copied())
        .unwrap_or(1_000_000);
    state.seats[0].hand.push(existing);
    let violations = check_pod_invariants(&state, &result, &config);
    assert!(
        violations
            .iter()
            .any(|v| v.kind == InvariantKind::CardDuplication)
    );
}

#[test]
fn invariant_checker_catches_negative_mana() {
    let config = ChaosSimConfig::default();
    let (mut state, result) = simulate_chaos_pod(
        9,
        999,
        TournamentFormat::Commander4p,
        ChaosScenario::CommanderTaxDrift,
        &config,
    );
    state.seats[0].mana_pool = -3;
    let violations = check_pod_invariants(&state, &result, &config);
    assert!(
        violations
            .iter()
            .any(|v| v.kind == InvariantKind::NegativeMana)
    );
}

#[test]
fn invariant_checker_catches_orphaned_stack_item() {
    let config = ChaosSimConfig::default();
    let (mut state, result) = simulate_chaos_pod(
        10,
        1010,
        TournamentFormat::Commander4p,
        ChaosScenario::CommanderTaxDrift,
        &config,
    );
    let victim_pid = state
        .seats
        .iter()
        .find(|s| !s.alive)
        .map_or(99, |s| s.player_id);
    state.stack.push(StackItem {
        object_id: 99_999_999,
        controller_id: victim_pid,
    });
    let violations = check_pod_invariants(&state, &result, &config);
    assert!(
        violations
            .iter()
            .any(|v| v.kind == InvariantKind::OrphanedStackItem)
    );
}

#[test]
fn invariant_checker_catches_out_of_order_and_duplicate_eliminations() {
    let config = ChaosSimConfig::default();
    let (state, mut result) = simulate_chaos_pod(
        11,
        2026,
        TournamentFormat::Commander5pStar,
        ChaosScenario::SimultaneousElimination,
        &config,
    );
    assert!(result.eliminations.len() >= 2);
    result.eliminations.swap(0, 1);
    let dup = result.eliminations[0];
    result.eliminations.push(EliminationRecord { ..dup });
    let violations = check_pod_invariants(&state, &result, &config);
    assert!(
        violations
            .iter()
            .any(|v| v.kind == InvariantKind::EliminationOrdering)
    );
}

#[test]
fn invariant_checker_catches_unbounded_loop_and_subgame_depth() {
    let config = ChaosSimConfig::default();
    let (mut state, mut result) = simulate_chaos_pod(
        12,
        1212,
        TournamentFormat::Commander4p,
        ChaosScenario::RecursiveSubgameCap,
        &config,
    );
    result.loop_steps_executed = config.max_loop_steps + 5;
    result.max_subgame_depth_reached = config.max_subgame_depth + 1;
    state.active_subgame_depth = 1;
    let violations = check_pod_invariants(&state, &result, &config);
    let unbounded_count = violations
        .iter()
        .filter(|v| v.kind == InvariantKind::UnboundedLoop)
        .count();
    assert!(unbounded_count >= 3);
}

#[test]
fn determinism_identical_seeds_match_and_different_seeds_diverge() -> Result<(), ChaosSimError> {
    let c1 = ChaosSimConfig {
        seed: 42_042,
        total_pods: 120,
        ..ChaosSimConfig::default()
    };
    let c2 = ChaosSimConfig { seed: 42_043, ..c1 };
    let r1 = run_chaos_simulation(&c1)?;
    let r2 = run_chaos_simulation(&c1)?;
    let r3 = run_chaos_simulation(&c2)?;
    assert_eq!(r1, r2);
    assert_eq!(r1.batch_digest, r2.batch_digest);
    assert_ne!(r1.batch_digest, r3.batch_digest);
    Ok(())
}

#[test]
fn config_validation_rejects_zero_limits() {
    assert!(matches!(
        run_chaos_simulation(&ChaosSimConfig {
            total_pods: 0,
            ..ChaosSimConfig::default()
        }),
        Err(ChaosSimError::InvalidConfig { .. })
    ));
    assert!(matches!(
        run_chaos_simulation(&ChaosSimConfig {
            max_turns_per_pod: 0,
            ..ChaosSimConfig::default()
        }),
        Err(ChaosSimError::InvalidConfig { .. })
    ));
    assert!(matches!(
        run_chaos_simulation(&ChaosSimConfig {
            max_loop_steps: 0,
            ..ChaosSimConfig::default()
        }),
        Err(ChaosSimError::InvalidConfig { .. })
    ));
    assert!(matches!(
        run_chaos_simulation(&ChaosSimConfig {
            max_subgame_depth: 0,
            ..ChaosSimConfig::default()
        }),
        Err(ChaosSimError::InvalidConfig { .. })
    ));
}

#[test]
fn showcase_report_and_json_roundtrip_verify_all_five_bridges() -> Result<(), ChaosSimError> {
    let report = run_commander_chaos_sim_showcase()?;
    assert!(report.all_checks_passed);
    assert_eq!(report.metrics.total_pods, 1_000);
    assert!(report.metrics.invariants.is_clean());
    assert!(report.bridges.all_bridges_ok);
    assert_eq!(report.bridges.tournament_formats_verified, 14);
    assert!(report.bridges.tournament_corpus_passed);
    assert_eq!(report.bridges.rules_audit_subgame_cases_passed, 10);
    assert_eq!(report.bridges.ai_playtest_pods, 4);
    assert!(report.bridges.ai_playtest_all_checks_passed);
    assert!(report.bridges.politics_bridge_ok);
    assert!(report.bridges.subgames_bridge_ok);

    let json = run_commander_chaos_sim_showcase_json()?;
    let decoded: CommanderChaosSimReport = serde_json::from_str(&json)?;
    assert_eq!(decoded, report);
    assert_ne!(decoded.report_digest, 0);
    Ok(())
}
