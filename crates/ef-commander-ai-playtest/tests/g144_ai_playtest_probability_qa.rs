#![forbid(unsafe_code)]

use ef_commander_ai_playtest::{
    ComplexPodQaConfig, POD_SEAT_COUNT, PlaytestError, PlaytestInvariantsConfig, PodPlaytestConfig,
    SCORE_MAX_BPS, TOTAL_BASIS_POINTS, hypergeom_at_least_one_bps, run_commander_ai_playtest,
    run_complex_pod_qa_suite, run_playtest_invariants_soak,
};

#[test]
fn g144_fairness_bps_conservation_and_seed_determinism() {
    let cfg = PodPlaytestConfig {
        seed: 0x1440_2026_0015,
        pods_count: 8,
        max_turns_per_pod: 40,
        max_actions_per_turn: 8,
    };
    let r1 = run_commander_ai_playtest(&cfg).expect("first playtest run");
    let r2 = run_commander_ai_playtest(&cfg).expect("second playtest run");
    assert_eq!(r1, r2);
    assert!(r1.all_checks_passed);
    assert!(r1.replay_determinism_ok);
    assert_eq!(r1.hidden_info_leaks, 0);

    let bps_sum: u32 = r1.seat_stats.iter().map(|s| s.win_rate_bps).sum();
    if r1.winners_decided > 0 {
        assert_eq!(bps_sum, TOTAL_BASIS_POINTS);
    } else {
        assert_eq!(bps_sum, 0);
    }
    assert!(r1.max_seat_skew_bps <= TOTAL_BASIS_POINTS);
}

#[test]
fn g144_soak_bounds_complex_pod_parity_and_hypergeom_monotonicity() {
    assert!(matches!(
        run_playtest_invariants_soak(&PlaytestInvariantsConfig {
            matches_count: 0,
            ..PlaytestInvariantsConfig::default()
        }),
        Err(PlaytestError::InvalidConfig { .. })
    ));
    assert!(matches!(
        run_playtest_invariants_soak(&PlaytestInvariantsConfig {
            cycles_per_match: 0,
            ..PlaytestInvariantsConfig::default()
        }),
        Err(PlaytestError::InvalidConfig { .. })
    ));

    let soak_cfg = PlaytestInvariantsConfig {
        seed: 0xBEEF_1440,
        matches_count: 4,
        cycles_per_match: 6,
        decklists_visible: false,
        initial_starters_per_seat: 2,
        initial_designs_per_seat: 3,
    };
    let s1 = run_playtest_invariants_soak(&soak_cfg).expect("soak 1");
    let s2 = run_playtest_invariants_soak(&soak_cfg).expect("soak 2");
    assert_eq!(s1, s2);
    assert!(s1.all_invariants_passed);
    assert!(s1.max_consecutive_passes <= POD_SEAT_COUNT);
    assert_eq!(s1.hidden_decklist_leaks, 0);
    assert_eq!(s1.starter_losses, 0);
    assert_eq!(s1.learned_design_losses, 0);

    let complex_cfg = ComplexPodQaConfig::default();
    let c1 = run_complex_pod_qa_suite(&complex_cfg);
    let c2 = run_complex_pod_qa_suite(&complex_cfg);
    assert_eq!(c1, c2);

    // Hypergeometric probability is monotonically non-decreasing in successes and draws.
    let mut prev_succ = 0u16;
    for k in [0u32, 1, 5, 10, 20, 40, 99] {
        let p = hypergeom_at_least_one_bps(99, k, 7);
        assert!(p <= SCORE_MAX_BPS);
        assert!(p >= prev_succ);
        prev_succ = p;
    }
    let mut prev_draw = 0u16;
    for d in [0u32, 1, 2, 5, 10, 30, 99] {
        let p = hypergeom_at_least_one_bps(99, 10, d);
        assert!(p <= SCORE_MAX_BPS);
        assert!(p >= prev_draw);
        prev_draw = p;
    }
}
