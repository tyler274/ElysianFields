#![forbid(unsafe_code)]

use ef_commander_chaos_simulator::{
    ChaosSimConfig, HARD_MAX_TOKEN_DRAW_CALLS, InvariantAuditSummary, InvariantKind,
    compute_token_batch_draw_count, run_chaos_simulation,
};

#[test]
fn token_batch_draw_count_caps_extreme_swarms_without_overflow() {
    assert_eq!(compute_token_batch_draw_count(0, 1_024, 64), (0, 0));
    assert_eq!(compute_token_batch_draw_count(100, 0, 0), (1, 100));

    let (draws, overflow) = compute_token_batch_draw_count(u64::MAX, 1_024, u32::MAX);
    assert_eq!(draws, HARD_MAX_TOKEN_DRAW_CALLS);
    let std_cap = u64::from(HARD_MAX_TOKEN_DRAW_CALLS - 1) * 1_024;
    assert_eq!(overflow, u64::MAX - std_cap);

    let (exact_draws, exact_overflow) = compute_token_batch_draw_count(4_096, 1_024, 4);
    assert_eq!((exact_draws, exact_overflow), (4, 0));
}

#[test]
fn chaos_simulation_is_deterministic_clean_and_rejects_invalid_configs() {
    let cfg = ChaosSimConfig {
        total_pods: 12,
        max_turns_per_pod: 16,
        ..ChaosSimConfig::default()
    };

    let run_a = run_chaos_simulation(&cfg).expect("chaos run A");
    let run_b = run_chaos_simulation(&cfg).expect("chaos run B");
    assert_eq!(run_a.batch_digest, run_b.batch_digest);
    assert_eq!(run_a.total_pods, 12);
    assert!(run_a.invariants.is_clean());
    assert_eq!(run_a.invariants.total_violations, 0);

    // Invalid zero-pod config fails closed.
    let bad = ChaosSimConfig {
        total_pods: 0,
        ..cfg
    };
    assert!(run_chaos_simulation(&bad).is_err());

    // Summary accounting saturates cleanly.
    let mut summary = InvariantAuditSummary::default();
    summary.record_pod(&[]);
    assert!(summary.is_clean());
    assert_eq!(summary.pods_checked, 1);
    let _ = InvariantKind::CommanderDamageInvariant;
}
