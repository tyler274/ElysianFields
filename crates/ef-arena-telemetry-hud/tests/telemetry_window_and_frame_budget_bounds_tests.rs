use ef_arena_telemetry_hud::{
    CRITICAL_FRAME_BUDGET_US, DEFAULT_MAX_DRAW_CALL_BUDGET, ELEVATED_FRAME_BUDGET_US,
    FrameBudgetAlertTier, MAX_TELEMETRY_WINDOW_CAP, MIN_TELEMETRY_WINDOW_CAP, TelemetryFrameSample,
    TelemetryRingWindow, WARNING_FRAME_BUDGET_US, clamp_telemetry_window_cap_pure,
    classify_frame_budget_alert_pure, enforce_percentile_ordering_pure, window_push_len_pure,
};

#[test]
fn ring_window_enforces_fixed_capacity_and_overwrites_oldest() {
    assert_eq!(clamp_telemetry_window_cap_pure(0), MIN_TELEMETRY_WINDOW_CAP);
    assert_eq!(
        clamp_telemetry_window_cap_pure(9_999),
        MAX_TELEMETRY_WINDOW_CAP
    );
    assert_eq!(window_push_len_pure(3, 4), 4);
    assert_eq!(window_push_len_pure(4, 4), 4);

    let mut win = TelemetryRingWindow::new_clamped(4);
    assert!(win.is_empty());
    assert_eq!(win.cap(), 4);
    assert!(win.frame_time_percentiles().is_none());

    for frame_time_us in [10_000_u32, 12_000, 14_000, 16_000, 22_000, 34_000] {
        win.push_sample(TelemetryFrameSample {
            frame_time_us,
            draw_calls: 96,
        });
        assert!(win.len() <= win.cap());
    }
    assert_eq!(win.len(), 4);
    assert_eq!(win.total_recorded(), 6);

    let pct = win.frame_time_percentiles().expect("non-empty window");
    assert_eq!(pct.sample_count, 4);
    assert_eq!(pct.min_us, 14_000);
    assert_eq!(pct.max_us, 34_000);
    assert!(pct.min_us <= pct.p50_us);
    assert!(pct.p50_us <= pct.p95_us);
    assert!(pct.p95_us <= pct.p99_us);
    assert!(pct.p99_us <= pct.max_us);
    assert_eq!(
        win.worst_alert_tier(DEFAULT_MAX_DRAW_CALL_BUDGET),
        FrameBudgetAlertTier::Critical
    );
}

#[test]
fn percentile_ordering_repairs_non_monotonic_inputs() {
    let ordered = enforce_percentile_ordering_pure(5, 10_000, 8_000, 15_000, 12_000, 14_000);
    assert_eq!(ordered.min_us, 10_000);
    assert_eq!(ordered.p50_us, 10_000);
    assert_eq!(ordered.p95_us, 15_000);
    assert_eq!(ordered.p99_us, 15_000);
    assert_eq!(ordered.max_us, 15_000);
}

#[test]
fn frame_budget_alert_tiers_are_monotonic_and_clamped() {
    assert_eq!(
        FrameBudgetAlertTier::from_rank_clamped(255),
        FrameBudgetAlertTier::Critical
    );
    assert_eq!(
        classify_frame_budget_alert_pure(12_000, 80, 0),
        FrameBudgetAlertTier::Healthy
    );
    assert_eq!(
        classify_frame_budget_alert_pure(ELEVATED_FRAME_BUDGET_US, 80, 128),
        FrameBudgetAlertTier::Elevated
    );
    assert_eq!(
        classify_frame_budget_alert_pure(WARNING_FRAME_BUDGET_US, 80, 128),
        FrameBudgetAlertTier::Warning
    );
    assert_eq!(
        classify_frame_budget_alert_pure(CRITICAL_FRAME_BUDGET_US, 80, 128),
        FrameBudgetAlertTier::Critical
    );

    assert_eq!(
        classify_frame_budget_alert_pure(10_000, 130, 128),
        FrameBudgetAlertTier::Elevated
    );
    assert_eq!(
        classify_frame_budget_alert_pure(10_000, 170, 128),
        FrameBudgetAlertTier::Warning
    );
    assert_eq!(
        classify_frame_budget_alert_pure(10_000, 220, 128),
        FrameBudgetAlertTier::Critical
    );
}
