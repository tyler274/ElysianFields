#![forbid(unsafe_code)]
//! Audit QA tests for `ef-arena-telemetry-hud` ring window caps, monotonic
//! percentile ordering, frame-budget alert tiers, and showcase determinism.

use ef_arena_telemetry_hud::{
    CRITICAL_FRAME_BUDGET_US, FrameBudgetAlertTier, MAX_TELEMETRY_WINDOW_CAP,
    MIN_TELEMETRY_WINDOW_CAP, TelemetryFrameSample, TelemetryRingWindow,
    clamp_telemetry_window_cap_pure, classify_frame_budget_alert_pure,
    compute_percentiles_from_sorted_pure, enforce_percentile_ordering_pure, percentile_index_pure,
    run_arena_telemetry_hud_showcase, window_push_len_pure,
};

#[test]
fn ring_window_percentiles_and_alert_tiers_stay_bounded_and_monotonic() {
    assert_eq!(clamp_telemetry_window_cap_pure(0), MIN_TELEMETRY_WINDOW_CAP);
    assert_eq!(
        clamp_telemetry_window_cap_pure(usize::MAX),
        MAX_TELEMETRY_WINDOW_CAP
    );
    assert_eq!(window_push_len_pure(100, 16), 16);
    assert_eq!(percentile_index_pure(10, 255), 9);

    let ordered = enforce_percentile_ordering_pure(5, 100, 50, 40, 30, 20);
    assert_eq!(ordered.min_us, 100);
    assert_eq!(ordered.p50_us, 100);
    assert_eq!(ordered.p95_us, 100);
    assert_eq!(ordered.p99_us, 100);
    assert_eq!(ordered.max_us, 100);
    assert!(compute_percentiles_from_sorted_pure(&[]).is_none());

    let mut ring = TelemetryRingWindow::new_clamped(4);
    for t in [12_000, 22_000, 27_000, CRITICAL_FRAME_BUDGET_US, 10_000] {
        ring.push_sample(TelemetryFrameSample {
            frame_time_us: t,
            draw_calls: 100,
        });
    }
    assert_eq!(ring.len(), 4);
    assert_eq!(ring.total_recorded(), 5);
    let pcts = ring.frame_time_percentiles().expect("percentiles");
    assert!(pcts.min_us <= pcts.p50_us);
    assert!(pcts.p50_us <= pcts.p95_us);
    assert!(pcts.p95_us <= pcts.p99_us);
    assert!(pcts.p99_us <= pcts.max_us);
    assert_eq!(ring.worst_alert_tier(200), FrameBudgetAlertTier::Critical);

    assert_eq!(
        FrameBudgetAlertTier::from_rank_clamped(250),
        FrameBudgetAlertTier::Critical
    );
    assert!(
        classify_frame_budget_alert_pure(10_000, 0, 0).rank()
            <= FrameBudgetAlertTier::Critical.rank()
    );

    let rep_a = run_arena_telemetry_hud_showcase();
    let rep_b = run_arena_telemetry_hud_showcase();
    assert_eq!(rep_a.digest, rep_b.digest);
    assert!(rep_a.hud_lod_telemetry.clarity_transition_secs.is_finite());
}
