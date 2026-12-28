#![forbid(unsafe_code)]
//! G146 4-player Commander AI playtest determinism, turn-cap, fairness conservation,
//! and zero hidden-info leak QA suite for `ef-commander-ai-playtest`.

use ef_commander_ai_playtest::{
    PlaytestError, PodOutcomeKind, PodPlaytestConfig, TOTAL_BASIS_POINTS,
    run_commander_ai_playtest, run_commander_ai_playtest_showcase,
};

#[test]
fn g146_ai_playtest_showcase_is_deterministic_leak_free_and_conserves_bps() {
    let first = run_commander_ai_playtest_showcase();
    let second = run_commander_ai_playtest_showcase();
    assert_eq!(first, second);
    assert!(first.all_checks_passed);
    assert!(first.replay_determinism_ok);
    assert_eq!(first.hidden_info_leaks, 0);
    assert_ne!(first.report_digest, 0);

    let wins_sum: usize = first.seat_stats.iter().map(|s| s.wins).sum();
    let bps_sum: u32 = first.seat_stats.iter().map(|s| s.win_rate_bps).sum();
    assert_eq!(wins_sum, first.winners_decided);
    if first.winners_decided > 0 {
        assert_eq!(bps_sum, TOTAL_BASIS_POINTS);
    } else {
        assert_eq!(bps_sum, 0);
    }
}

#[test]
fn g146_ai_playtest_rejects_zero_caps_and_bounds_short_pods() {
    for bad in [
        PodPlaytestConfig {
            pods_count: 0,
            ..PodPlaytestConfig::default()
        },
        PodPlaytestConfig {
            max_turns_per_pod: 0,
            ..PodPlaytestConfig::default()
        },
        PodPlaytestConfig {
            max_actions_per_turn: 0,
            ..PodPlaytestConfig::default()
        },
    ] {
        assert!(matches!(
            run_commander_ai_playtest(&bad),
            Err(PlaytestError::InvalidConfig { .. })
        ));
    }

    let report = run_commander_ai_playtest(&PodPlaytestConfig {
        seed: 2026,
        pods_count: 4,
        max_turns_per_pod: 1,
        max_actions_per_turn: 2,
    })
    .expect("short bounded pod succeeds");
    assert_eq!(report.pods_played, 4);
    assert!(report.replay_determinism_ok);
    assert_eq!(report.hidden_info_leaks, 0);
    assert!(report.all_checks_passed);
    assert!(report.winners_decided + report.loop_draws <= report.pods_played);
    let _ = PodOutcomeKind::TurnCapReached;
}
