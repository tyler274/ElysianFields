//! Integration QA tests for deterministic 4-player Commander chaos simulations,
//! turn-cap termination, and seat/life/outcome conservation.

use ef_commander_chaos_simulator::{
    BoundedChaosPod, ChaosBoundsError, ChaosScenario, ChaosSimConfig, ChaosSimError,
    ChaosTerminationReason, DEFAULT_TOKEN_STORM_CAP, MAX_CHAOS_TURN_CAP, PodOutcomeKind,
    check_pod_invariants, init_pod_state, run_chaos_simulation, simulate_chaos_pod,
};
use ef_mtg_tournament::TournamentFormat;

#[test]
fn same_seed_produces_identical_outcomes_and_different_seeds_diverge() -> Result<(), ChaosSimError>
{
    let config = ChaosSimConfig {
        total_pods: 40,
        seed: 0xC0FF_EE42_0000_0001,
        ..ChaosSimConfig::default()
    };
    let config_same = ChaosSimConfig { ..config };
    let config_other = ChaosSimConfig {
        seed: 0xC0FF_EE42_0000_0002,
        ..config
    };

    for scenario in ChaosScenario::ALL {
        let (s1, r1) = simulate_chaos_pod(
            0,
            config.seed,
            TournamentFormat::Commander4p,
            scenario,
            &config,
        );
        let (s2, r2) = simulate_chaos_pod(
            0,
            config.seed,
            TournamentFormat::Commander4p,
            scenario,
            &config,
        );
        assert_eq!(s1, s2, "state mismatch for {scenario:?}");
        assert_eq!(r1, r2, "result mismatch for {scenario:?}");
        assert!(
            check_pod_invariants(&s1, &r1, &config).is_empty(),
            "invariant violation for {scenario:?}"
        );
    }

    let m1 = run_chaos_simulation(&config)?;
    let m2 = run_chaos_simulation(&config_same)?;
    let m3 = run_chaos_simulation(&config_other)?;
    assert_eq!(m1.batch_digest, m2.batch_digest);
    assert_eq!(m1.winner_pods, m2.winner_pods);
    assert_eq!(m1.total_eliminations, m2.total_eliminations);
    assert_ne!(m1.batch_digest, m3.batch_digest);
    assert!(m1.invariants.is_clean());
    assert!(m3.invariants.is_clean());
    Ok(())
}

#[test]
fn turn_cap_termination_holds_across_seeds_and_bounded_pods() -> Result<(), ChaosBoundsError> {
    let seeds = [0_u64, 1, 42, 0xDEAD_BEEF, u64::MAX];
    let turn_caps = [1_u32, 5, 25, MAX_CHAOS_TURN_CAP];

    for &seed in &seeds {
        for &cap in &turn_caps {
            let mut pod = BoundedChaosPod::new(seed, 0, 4, cap, DEFAULT_TOKEN_STORM_CAP)?;
            let mut steps = 0_u32;
            loop {
                let term = pod.advance_turn()?;
                steps += 1;
                if term.is_terminal() {
                    assert_eq!(term, ChaosTerminationReason::TurnCapReached);
                    break;
                }
                assert!(steps < cap, "pod exceeded configured turn cap {cap}");
            }
            assert_eq!(steps, cap);
            assert_eq!(pod.turn(), cap);
            assert!(pod.is_token_conserved());
            assert_eq!(
                pod.advance_turn(),
                Err(ChaosBoundsError::PodAlreadyTerminated {
                    reason: ChaosTerminationReason::TurnCapReached,
                })
            );

            // Re-running with the same seed and cap yields an identical digest.
            let mut replay = BoundedChaosPod::new(seed, 0, 4, cap, DEFAULT_TOKEN_STORM_CAP)?;
            for _ in 0..cap {
                let _ = replay.advance_turn()?;
            }
            assert_eq!(pod.digest_u64(), replay.digest_u64());
        }
    }

    let tight_cfg = ChaosSimConfig {
        max_turns_per_pod: 10,
        ..ChaosSimConfig::default()
    };
    for idx in 0..24_usize {
        let scenario = ChaosScenario::ALL[idx % ChaosScenario::ALL.len()];
        let (state, result) = simulate_chaos_pod(
            idx,
            0x5EED_0000_0000_0000 ^ (idx as u64),
            TournamentFormat::Commander4p,
            scenario,
            &tight_cfg,
        );
        assert!(result.turns_played <= tight_cfg.max_turns_per_pod);
        assert!(check_pod_invariants(&state, &result, &tight_cfg).is_empty());
    }
    Ok(())
}

#[test]
fn seat_life_outcome_and_win_rate_conservation_across_permutations() -> Result<(), ChaosSimError> {
    let initial = init_pod_state(0, TournamentFormat::Commander4p);
    assert_eq!(initial.seats.len(), 4);
    assert_eq!(initial.commander_damage_threshold, 21);
    for seat in &initial.seats {
        assert_eq!(seat.life, 40);
        assert!(seat.alive);
    }

    let mut wins_by_seat = [0_usize; 4];
    let mut outcome_total = 0_usize;
    let cfg = ChaosSimConfig::default();

    let total_cases = 60_usize;
    for idx in 0..total_cases {
        let scenario = ChaosScenario::ALL[idx % ChaosScenario::ALL.len()];
        let seed = 0x1234_5678_9ABC_DEF0_u64.wrapping_add((idx as u64) * 0x9E37_79B9);
        let (state, result) =
            simulate_chaos_pod(idx, seed, TournamentFormat::Commander4p, scenario, &cfg);
        assert_eq!(result.seat_count, 4);
        assert!(check_pod_invariants(&state, &result, &cfg).is_empty());
        outcome_total += 1;

        match result.outcome {
            PodOutcomeKind::WinnerDecided => {
                let winner = result
                    .winner_player_id
                    .expect("WinnerDecided must name winner_player_id");
                let seat_idx = (winner as usize)
                    .checked_sub(1)
                    .expect("player_id is 1-based");
                assert!(seat_idx < 4, "winner seat {winner} out of 4p range");
                wins_by_seat[seat_idx] += 1;
            }
            PodOutcomeKind::SimultaneousDraw
            | PodOutcomeKind::MandatoryLoopDraw
            | PodOutcomeKind::LoopStepCapExit
            | PodOutcomeKind::TurnCapReached => {
                assert_eq!(result.winner_player_id, None);
            }
        }
    }
    assert_eq!(outcome_total, total_cases);
    let total_wins: usize = wins_by_seat.iter().sum();
    assert!(total_wins <= total_cases);

    // Batch-level format and outcome conservation.
    let batch_cfg = ChaosSimConfig {
        total_pods: 120,
        seed: 0xA11C_EB0B_0000_0042,
        ..ChaosSimConfig::default()
    };
    let batch = run_chaos_simulation(&batch_cfg)?;
    assert!(batch.invariants.is_clean());
    assert_eq!(
        batch.pods_4p + batch.pods_5p + batch.pods_6p,
        batch.total_pods
    );
    assert_eq!(
        batch.winner_pods
            + batch.simultaneous_draw_pods
            + batch.mandatory_loop_draw_pods
            + batch.loop_step_cap_pods
            + batch.turn_cap_pods,
        batch.total_pods
    );

    // Bounded token storm conservation and single-survivor termination.
    let mut bounded = BoundedChaosPod::new(77, 1, 4, 20, 500).expect("valid bounded pod");
    let (g1, d1) = bounded.spawn_tokens(300).expect("spawn 300");
    assert_eq!((g1, d1), (300, 0));
    assert_eq!(bounded.destroy_tokens(100), 100);
    assert!(bounded.is_token_conserved());
    let (g2, d2) = bounded.spawn_tokens(400).expect("spawn saturates cap");
    assert_eq!((g2, d2), (300, 100));
    assert_eq!(g2 + d2, 400);
    assert!(bounded.is_token_conserved());
    assert_eq!(
        bounded.termination(),
        ChaosTerminationReason::TokenStormCapExceeded
    );

    let mut elim_pod = BoundedChaosPod::new(99, 2, 4, 20, 500).expect("valid elim pod");
    assert_eq!(
        elim_pod.eliminate_player().expect("e1"),
        ChaosTerminationReason::Active
    );
    assert_eq!(
        elim_pod.eliminate_player().expect("e2"),
        ChaosTerminationReason::Active
    );
    assert_eq!(
        elim_pod.eliminate_player().expect("e3"),
        ChaosTerminationReason::SingleSurvivor
    );
    assert_eq!(elim_pod.alive_players(), 1);
    Ok(())
}
