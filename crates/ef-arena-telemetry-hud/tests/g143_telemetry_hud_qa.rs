//! G143.12 QA suite for `ef-arena-telemetry-hud`.
//!
//! Covers fixed-capacity telemetry ring-window FIFO wrap bounds, integer
//! percentile ordering and alert-tier clamping, pure-ASCII formatting across
//! all 5 color-vision profiles, and deterministic report digests.

#![forbid(unsafe_code)]

use ef_arena_telemetry_hud::{
    CRITICAL_FRAME_BUDGET_US, ColorVisionProfile, ELEVATED_FRAME_BUDGET_US, FrameBudgetAlertTier,
    MAX_SUPPORTED_HESITATION_SECS, MAX_SUPPORTED_TOKEN_COUNT, MAX_TELEMETRY_WINDOW_CAP,
    MIN_TELEMETRY_WINDOW_CAP, TARGET_60FPS_FRAME_BUDGET_US, TelemetryFrameSample,
    TelemetryRingWindow, WARNING_FRAME_BUDGET_US, build_arena_telemetry_hud,
    clamp_telemetry_window_cap_pure, classify_frame_budget_alert_pure,
    enforce_percentile_ordering_pure, window_push_len_pure,
};

#[test]
fn ring_window_fifo_bounds_percentiles_and_alert_tier_clamping() {
    assert_eq!(clamp_telemetry_window_cap_pure(0), MIN_TELEMETRY_WINDOW_CAP);
    assert_eq!(
        clamp_telemetry_window_cap_pure(usize::MAX),
        MAX_TELEMETRY_WINDOW_CAP
    );
    assert_eq!(window_push_len_pure(3, 4), 4);
    assert_eq!(window_push_len_pure(4, 4), 4);

    let mut win = TelemetryRingWindow::new_clamped(4);
    assert!(win.is_empty());
    assert!(win.frame_time_percentiles().is_none());

    // Push 6 samples so the oldest 2 (1000, 2000) are evicted in FIFO order.
    for us in [1_000_u32, 2_000, 12_000, 18_000, 26_000, 40_000] {
        win.push_sample(TelemetryFrameSample {
            frame_time_us: us,
            draw_calls: 250,
        });
    }
    assert_eq!(win.len(), 4);
    assert_eq!(win.total_recorded(), 6);

    let p = win.frame_time_percentiles().expect("percentiles present");
    assert_eq!(p.sample_count, 4);
    assert_eq!(p.min_us, 12_000);
    assert_eq!(p.max_us, 40_000);
    assert!(p.min_us <= p.p50_us && p.p50_us <= p.p95_us && p.p95_us <= p.p99_us);
    assert!(p.p99_us <= p.max_us);

    // Ordering sanitizer enforces monotonicity even on inverted raw values.
    let ord = enforce_percentile_ordering_pure(5, 50_000, 10_000, 30_000, 20_000, 5_000);
    assert!(
        ord.min_us <= ord.p50_us
            && ord.p50_us <= ord.p95_us
            && ord.p95_us <= ord.p99_us
            && ord.p99_us <= ord.max_us
    );

    // Frame-budget alert tiers advance monotonically across exact thresholds.
    assert_eq!(
        classify_frame_budget_alert_pure(TARGET_60FPS_FRAME_BUDGET_US, 100, 1_000),
        FrameBudgetAlertTier::Healthy
    );
    assert_eq!(
        classify_frame_budget_alert_pure(ELEVATED_FRAME_BUDGET_US, 100, 1_000),
        FrameBudgetAlertTier::Elevated
    );
    assert_eq!(
        classify_frame_budget_alert_pure(WARNING_FRAME_BUDGET_US, 100, 1_000),
        FrameBudgetAlertTier::Warning
    );
    assert_eq!(
        classify_frame_budget_alert_pure(CRITICAL_FRAME_BUDGET_US, 100, 1_000),
        FrameBudgetAlertTier::Critical
    );
    assert_eq!(
        FrameBudgetAlertTier::from_rank_clamped(255),
        FrameBudgetAlertTier::Critical
    );
}

#[test]
fn telemetry_reports_reject_out_of_bounds_inputs_and_stay_ascii_deterministic() {
    assert!(
        build_arena_telemetry_hud(
            ColorVisionProfile::Standard,
            MAX_SUPPORTED_TOKEN_COUNT + 1,
            0
        )
        .is_err()
    );
    assert!(
        build_arena_telemetry_hud(
            ColorVisionProfile::Standard,
            100,
            MAX_SUPPORTED_HESITATION_SECS + 1
        )
        .is_err()
    );

    for profile in ColorVisionProfile::ALL {
        let a = build_arena_telemetry_hud(profile, 1_024, 45).expect("report a");
        let b = build_arena_telemetry_hud(profile, 1_024, 45).expect("report b");
        assert_eq!(a.digest, b.digest);
        for hint in &a.hud_lod_telemetry.hint_priority_queue {
            assert!(hint.headline.is_ascii());
        }
        assert!(profile.as_str().is_ascii());
        assert!(profile.label().is_ascii());
    }
}
