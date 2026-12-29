//! Integration tests and wall-clock benchmarks for massive 4-player Commander
//! scale, 1,000+ token-swarm growth, complex CR 613 layer/timestamp chains,
//! recursive CR 727 subgame nesting, and the 100-match Rule-0 policy matrix.

#![forbid(unsafe_code)]

use std::time::Instant;

use ef_commander_chaos_simulator::{
    ChaosSimError, DEFAULT_POLICY_MATRIX_MATCHES, DEFAULT_SCALE_BENCH_SEED,
    DEFAULT_TOKEN_SWARM_CAP, DEFAULT_TOKEN_SWARM_TARGET, DEFAULT_TOKEN_SWARM_TICKS,
    PolicyMatrixCell, TokenSwarmBoard, TokenSwarmConfig, run_layer_and_subgame_stress,
    run_policy_stress_matrix, run_token_swarm_scenario, step_token_swarm_tick,
};

fn percentile_ms(samples_ms: &[f64], p_num: usize, p_den: usize) -> f64 {
    if samples_ms.is_empty() {
        return 0.0;
    }
    let mut sorted = samples_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let len = sorted.len();
    let idx = (len.saturating_mul(p_num)).saturating_sub(1) / p_den;
    sorted[idx.min(len - 1)]
}

#[test]
fn token_swarm_1024_plus_benchmark_under_16_6ms_and_deterministic() -> Result<(), ChaosSimError> {
    let config = TokenSwarmConfig {
        seed: DEFAULT_SCALE_BENCH_SEED,
        target_min_tokens: DEFAULT_TOKEN_SWARM_TARGET,
        max_tokens_cap: 1_536,
        ticks: DEFAULT_TOKEN_SWARM_TICKS,
        doubling_season_count: 2,
        cathars_crusade_active: true,
    };

    // Timed per-tick run across 64 ticks (recording steady-state ticks with >= 1,024 live tokens).
    let mut board = TokenSwarmBoard::new(config.seed, config.max_tokens_cap);
    let mut all_tick_ms = Vec::with_capacity(config.ticks);
    let mut steady_tick_ms = Vec::with_capacity(config.ticks);
    let mut all_conserved = true;
    let mut peak_tokens = board.tokens.len();

    for tick_idx in 0..config.ticks {
        let start = Instant::now();
        let summary = step_token_swarm_tick(&mut board, tick_idx, &config);
        let elapsed_ms = start.elapsed().as_secs_f64() * 1_000.0;
        all_tick_ms.push(elapsed_ms);
        if summary.live_tokens_after >= config.target_min_tokens {
            steady_tick_ms.push(elapsed_ms);
        }
        peak_tokens = peak_tokens.max(summary.live_tokens_after);
        all_conserved &= summary.bucket_parity_ok;
    }

    let timed_hash = board.state_hash();
    let all_p50 = percentile_ms(&all_tick_ms, 50, 100);
    let all_p95 = percentile_ms(&all_tick_ms, 95, 100);
    let all_max = all_tick_ms.iter().copied().fold(0.0_f64, f64::max);
    let steady_p50 = percentile_ms(&steady_tick_ms, 50, 100);
    let steady_p95 = percentile_ms(&steady_tick_ms, 95, 100);
    let steady_max = steady_tick_ms.iter().copied().fold(0.0_f64, f64::max);

    eprintln!(
        "TOKEN_SWARM_1024 peak={} final={} seats={:?} buckets={} steady_ticks={} ds_apps={} cc_counters={} sba_cleared={} all_ms(p50={:.4},p95={:.4},max={:.4}) steady_ms(p50={:.4},p95={:.4},max={:.4}) hash={:#018x}",
        peak_tokens,
        board.tokens.len(),
        board.per_seat_counts(),
        board.buckets.len(),
        steady_tick_ms.len(),
        board.doubling_season_applications,
        board.cathars_counters_applied,
        board.tokens_cleared_by_sba,
        all_p50,
        all_p95,
        all_max,
        steady_p50,
        steady_p95,
        steady_max,
        timed_hash,
    );

    assert!(peak_tokens >= 1_024);
    assert!(board.tokens.len() >= 1_024);
    assert!(steady_tick_ms.len() >= 48);
    assert!(all_conserved);
    assert!(board.rebuild_and_verify_buckets());
    assert!(board.doubling_season_applications > 0);
    assert!(board.cathars_counters_applied > 0);
    assert!(
        steady_p95 < 16.6,
        "steady-state p95 tick time exceeded 16.6 ms budget: {steady_p95:.4} ms"
    );
    assert!(
        all_max < 16.6,
        "max tick time exceeded 16.6 ms budget: {all_max:.4} ms"
    );

    // Determinism check against canonical runner.
    let rep_a = run_token_swarm_scenario(&config)?;
    let rep_b = run_token_swarm_scenario(&config)?;
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.replay_hash, timed_hash);
    assert!(rep_a.all_buckets_conserved);
    Ok(())
}

#[test]
fn token_swarm_4096_cap_stress_zero_panic_and_deterministic() -> Result<(), ChaosSimError> {
    let config = TokenSwarmConfig {
        seed: DEFAULT_SCALE_BENCH_SEED ^ 0x4096,
        target_min_tokens: 1_024,
        max_tokens_cap: DEFAULT_TOKEN_SWARM_CAP,
        ticks: 48,
        doubling_season_count: 3,
        cathars_crusade_active: true,
    };

    let mut board = TokenSwarmBoard::new(config.seed, config.max_tokens_cap);
    let mut tick_ms = Vec::with_capacity(config.ticks);
    let mut peak = board.tokens.len();
    for tick_idx in 0..config.ticks {
        let start = Instant::now();
        let summary = step_token_swarm_tick(&mut board, tick_idx, &config);
        tick_ms.push(start.elapsed().as_secs_f64() * 1_000.0);
        peak = peak.max(summary.live_tokens_after);
        assert!(summary.bucket_parity_ok);
    }

    let p50 = percentile_ms(&tick_ms, 50, 100);
    let p95 = percentile_ms(&tick_ms, 95, 100);
    let max_ms = tick_ms.iter().copied().fold(0.0_f64, f64::max);
    let hash = board.state_hash();

    eprintln!(
        "TOKEN_SWARM_4096 peak={} final={} seats={:?} buckets={} ds_apps={} cc_counters={} ms(p50={:.4},p95={:.4},max={:.4}) hash={:#018x}",
        peak,
        board.tokens.len(),
        board.per_seat_counts(),
        board.buckets.len(),
        board.doubling_season_applications,
        board.cathars_counters_applied,
        p50,
        p95,
        max_ms,
        hash,
    );

    assert_eq!(peak, DEFAULT_TOKEN_SWARM_CAP);
    assert!(board.rebuild_and_verify_buckets());
    let rep = run_token_swarm_scenario(&config)?;
    assert_eq!(rep.replay_hash, hash);
    assert!(
        p95 < 16.6,
        "4,096-token p95 tick time exceeded 16.6 ms budget: {p95:.4} ms"
    );
    Ok(())
}

#[test]
fn layer_timestamp_and_recursive_shahrazad_stress_deterministic() -> Result<(), ChaosSimError> {
    let start = Instant::now();
    let rep_a = run_layer_and_subgame_stress()?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1_000.0;
    let rep_b = run_layer_and_subgame_stress()?;

    eprintln!(
        "LAYER_AND_SUBGAME elapsed_ms={:.4} cases={} all_passed={} subgame_peak={} ovf_rejected={} lib_restored={} lives={:?} cmdr_ok={} exact_ok={} sub_digest={:#018x} replay_hash={:#018x}",
        elapsed_ms,
        rep_a.layer_cases.len(),
        rep_a.all_passed,
        rep_a.subgame.peak_depth_reached,
        rep_a.subgame.overflow_rejected,
        rep_a.subgame.total_library_cards_restored,
        rep_a.subgame.final_lives,
        rep_a.subgame.commander_state_preserved,
        rep_a.subgame.exact_restoration_verified,
        rep_a.subgame.replay_digest,
        rep_a.replay_hash,
    );
    for case in &rep_a.layer_cases {
        eprintln!(
            "  LAYER_CASE id={} passed={} types={:?} kw={} pt={:?} cycles={:?} digest={:#018x}",
            case.id,
            case.passed,
            case.final_types,
            case.final_keyword_count,
            case.final_pt,
            case.detected_cycles,
            case.digest,
        );
    }

    assert!(rep_a.all_passed);
    assert_eq!(rep_a.layer_cases.len(), 7);
    assert!(rep_a.layer_cases.iter().all(|c| c.passed));
    assert_eq!(rep_a.subgame.peak_depth_reached, 3);
    assert!(rep_a.subgame.overflow_rejected);
    assert!(rep_a.subgame.unwound_to_zero);
    assert!(rep_a.subgame.commander_state_preserved);
    assert!(rep_a.subgame.exact_restoration_verified);
    assert_eq!(rep_a.subgame.final_lives, [40, 20, 40, 20]);
    assert_eq!(rep_a.subgame.total_library_cards_restored, 60);
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.replay_hash, rep_b.replay_hash);
    Ok(())
}

#[test]
fn policy_matrix_100_matches_zero_violations_and_zero_leaks() -> Result<(), ChaosSimError> {
    let start = Instant::now();
    let rep_a = run_policy_stress_matrix(DEFAULT_SCALE_BENCH_SEED, DEFAULT_POLICY_MATRIX_MATCHES)?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1_000.0;
    let rep_b = run_policy_stress_matrix(DEFAULT_SCALE_BENCH_SEED, DEFAULT_POLICY_MATRIX_MATCHES)?;

    eprintln!(
        "POLICY_MATRIX_100 elapsed_ms={:.4} matches={} hashes={} inv_viol={} closed_leaks={} open_priv_leaks={} all_ok={} digest={:#018x}",
        elapsed_ms,
        rep_a.total_matches,
        rep_a.distinct_ruleset_hashes,
        rep_a.total_invariant_violations,
        rep_a.total_hidden_zone_leaks,
        rep_a.total_open_hand_library_leaks,
        rep_a.all_checks_passed,
        rep_a.replay_digest,
    );
    for cell in &rep_a.cells {
        eprintln!(
            "  POLICY_CELL label={} matches={} hash={:#018x} inv_viol={} leaks={} unauth_rej={} ante_ok={} forged_ok={}",
            cell.label,
            cell.matches_played,
            cell.effective_ruleset_hash,
            cell.invariant_violations,
            cell.hidden_zone_leaks,
            cell.unauthorized_override_rejections,
            cell.ante_gate_checks_passed,
            cell.forged_policy_checks_passed,
        );
    }

    assert_eq!(rep_a.total_matches, 100);
    assert_eq!(rep_a.distinct_ruleset_hashes, PolicyMatrixCell::ALL.len());
    assert_eq!(rep_a.total_invariant_violations, 0);
    assert_eq!(rep_a.total_hidden_zone_leaks, 0);
    assert_eq!(rep_a.total_open_hand_library_leaks, 0);
    assert!(rep_a.all_checks_passed);
    assert_eq!(rep_a, rep_b);
    assert_eq!(rep_a.replay_digest, rep_b.replay_digest);
    Ok(())
}

#[test]
fn token_swarm_rejects_invalid_configs() {
    assert!(
        run_token_swarm_scenario(&TokenSwarmConfig {
            ticks: 0,
            ..TokenSwarmConfig::default()
        })
        .is_err()
    );
    assert!(
        run_token_swarm_scenario(&TokenSwarmConfig {
            target_min_tokens: 0,
            ..TokenSwarmConfig::default()
        })
        .is_err()
    );
    assert!(
        run_token_swarm_scenario(&TokenSwarmConfig {
            target_min_tokens: 2_000,
            max_tokens_cap: 1_000,
            ..TokenSwarmConfig::default()
        })
        .is_err()
    );
    assert!(run_policy_stress_matrix(1, 0).is_err());
}
