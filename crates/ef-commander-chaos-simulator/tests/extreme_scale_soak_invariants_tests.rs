#![forbid(unsafe_code)]
//! Integration tests for extreme-scale token batching caps, bounded LIFO
//! chaos stacks, auto-pass deadlock breaking, and reduced-motion lightning caps.

use ef_commander_chaos_simulator::{
    BoundedChaosStack, EXTREME_CHAOS_KANI_HARNESS_COUNT, ExtremeScaleSoakConfig,
    HARD_MAX_LIFO_STACK_DEPTH, HARD_MAX_TOKEN_DRAW_CALLS, REDUCED_MOTION_LIGHTNING_MIN_COOLDOWN_MS,
    REDUCED_MOTION_LIGHTNING_PEAK_BPS, clamp_chaos_lightning_burst, compute_token_batch_draw_count,
    run_extreme_scale_chaos_soak, step_auto_pass_cycle,
};

#[test]
fn extreme_scale_chaos_soak_is_deterministic_and_enforces_all_hard_caps() {
    assert_eq!(EXTREME_CHAOS_KANI_HARNESS_COUNT, 2);
    let cfg = ExtremeScaleSoakConfig::default();
    let r1 = run_extreme_scale_chaos_soak(cfg);
    let r2 = run_extreme_scale_chaos_soak(cfg);
    assert_eq!(r1, r2);
    assert_eq!(r1.soak_digest_hex.len(), 16);
    assert!(r1.peak_logical_tokens >= 10_000);
    assert!(r1.peak_token_draw_calls <= HARD_MAX_TOKEN_DRAW_CALLS);
    assert!(r1.peak_stack_depth <= HARD_MAX_LIFO_STACK_DEPTH);
    assert!(r1.auto_pass_cycles_closed > 0);
    assert!(r1.max_lightning_peak_bps <= REDUCED_MOTION_LIGHTNING_PEAK_BPS);
    assert!(r1.min_lightning_cooldown_ms >= REDUCED_MOTION_LIGHTNING_MIN_COOLDOWN_MS);
}

#[test]
fn token_batch_lifo_stack_autopass_and_lightning_edges_stay_bounded() {
    let (draws_zero, ov_zero) = compute_token_batch_draw_count(0, 1_024, 64);
    assert_eq!((draws_zero, ov_zero), (0, 0));

    let (draws_huge, ov_huge) = compute_token_batch_draw_count(1_000_000, 1_024, 100);
    assert_eq!(draws_huge, HARD_MAX_TOKEN_DRAW_CALLS);
    assert!(ov_huge > 0);

    let mut stack = BoundedChaosStack::new();
    for i in 0..(HARD_MAX_LIFO_STACK_DEPTH + 10) {
        let _ = stack.push_bounded(i as u64);
    }
    assert_eq!(stack.items.len(), HARD_MAX_LIFO_STACK_DEPTH);
    assert_eq!(stack.truncated_pushes, 10);

    let (p1, c1) = step_auto_pass_cycle(0, 4, false);
    assert_eq!((p1, c1), (1, false));
    let (p4, c4) = step_auto_pass_cycle(3, 4, false);
    assert_eq!((p4, c4), (0, true));

    let b = clamp_chaos_lightning_burst(10_000, 100, true);
    assert_eq!(b.peak_bps, REDUCED_MOTION_LIGHTNING_PEAK_BPS);
    assert_eq!(b.cooldown_ms, REDUCED_MOTION_LIGHTNING_MIN_COOLDOWN_MS);
}
