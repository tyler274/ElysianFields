//! Integration QA tests for Arena Telemetry HUD frame-time ring window,
//! percentile monotonicity, draw-call/frame budget alert tiers, pure-ASCII labels,
//! and deterministic report digests.

#![forbid(unsafe_code)]

use ef_arena_telemetry_hud::{
    AccessibilityError, CRITICAL_FRAME_BUDGET_US, ColorVisionProfile, DEFAULT_MAX_DRAW_CALL_BUDGET,
    DEFAULT_TELEMETRY_WINDOW_CAP, ELEVATED_FRAME_BUDGET_US, FrameBudgetAlertTier,
    MAX_SUPPORTED_HESITATION_SECS, MAX_SUPPORTED_TOKEN_COUNT, MAX_TELEMETRY_WINDOW_CAP,
    MIN_TELEMETRY_WINDOW_CAP, TARGET_60FPS_FRAME_BUDGET_US, TelemetryFrameSample,
    TelemetryHudError, TelemetryRingWindow, WARNING_FRAME_BUDGET_US, WCAG_AA_MIN_CONTRAST_X100,
    WCAG_AAA_MIN_CONTRAST_X100, all_shape_glyphs_unique, build_accessible_mana_palette,
    build_arena_telemetry_hud, clamp_telemetry_window_cap_pure, classify_frame_budget_alert_pure,
    compute_percentiles_from_sorted_pure, enforce_percentile_ordering_pure, parse_hex_rgb,
    percentile_index_pure, run_arena_telemetry_hud_showcase, window_push_len_pure,
};

#[test]
fn telemetry_ring_window_clamping_and_percentile_monotonicity() {
    assert_eq!(clamp_telemetry_window_cap_pure(0), MIN_TELEMETRY_WINDOW_CAP);
    assert_eq!(
        clamp_telemetry_window_cap_pure(DEFAULT_TELEMETRY_WINDOW_CAP),
        DEFAULT_TELEMETRY_WINDOW_CAP
    );
    assert_eq!(
        clamp_telemetry_window_cap_pure(usize::MAX),
        MAX_TELEMETRY_WINDOW_CAP
    );
    assert_eq!(window_push_len_pure(0, 0), MIN_TELEMETRY_WINDOW_CAP);
    assert_eq!(window_push_len_pure(usize::MAX, 16), 16);

    assert_eq!(compute_percentiles_from_sorted_pure(&[]), None);
    let ordered = enforce_percentile_ordering_pure(5, 10_000, 5_000, 4_000, 3_000, 2_000);
    assert_eq!(ordered.min_us, 10_000);
    assert_eq!(ordered.p50_us, 10_000);
    assert_eq!(ordered.p95_us, 10_000);
    assert_eq!(ordered.p99_us, 10_000);
    assert_eq!(ordered.max_us, 10_000);

    assert!(percentile_index_pure(100, 50) <= percentile_index_pure(100, 95));
    assert!(percentile_index_pure(100, 95) <= percentile_index_pure(100, 99));
    assert!(percentile_index_pure(100, u8::MAX) < 100);

    let mut ring = TelemetryRingWindow::new_clamped(4);
    assert!(ring.is_empty());
    assert!(ring.frame_time_percentiles().is_none());
    for ft in [8_000u32, 16_000, 22_000, 28_000, 40_000, 12_000] {
        ring.push_sample(TelemetryFrameSample {
            frame_time_us: ft,
            draw_calls: 64,
        });
    }
    assert_eq!(ring.len(), 4);
    assert_eq!(ring.total_recorded(), 6);
    let pct = ring.frame_time_percentiles().expect("percentiles");
    assert_eq!(pct.sample_count, 4);
    assert!(pct.min_us <= pct.p50_us);
    assert!(pct.p50_us <= pct.p95_us);
    assert!(pct.p95_us <= pct.p99_us);
    assert!(pct.p99_us <= pct.max_us);
    assert_eq!(
        ring.worst_alert_tier(DEFAULT_MAX_DRAW_CALL_BUDGET),
        FrameBudgetAlertTier::Critical
    );
}

#[test]
fn frame_budget_alert_tier_clamping_and_monotonic_thresholds() {
    assert_eq!(
        FrameBudgetAlertTier::from_rank_clamped(0),
        FrameBudgetAlertTier::Healthy
    );
    assert_eq!(
        FrameBudgetAlertTier::from_rank_clamped(u8::MAX),
        FrameBudgetAlertTier::Critical
    );

    assert_eq!(
        classify_frame_budget_alert_pure(TARGET_60FPS_FRAME_BUDGET_US - 1, 100, 0),
        FrameBudgetAlertTier::Healthy
    );
    assert_eq!(
        classify_frame_budget_alert_pure(ELEVATED_FRAME_BUDGET_US, 100, 128),
        FrameBudgetAlertTier::Elevated
    );
    assert_eq!(
        classify_frame_budget_alert_pure(WARNING_FRAME_BUDGET_US, 100, 128),
        FrameBudgetAlertTier::Warning
    );
    assert_eq!(
        classify_frame_budget_alert_pure(CRITICAL_FRAME_BUDGET_US, 100, 128),
        FrameBudgetAlertTier::Critical
    );

    // Draw-call escalation independently elevates alert tier.
    assert_eq!(
        classify_frame_budget_alert_pure(8_000, 129, 128),
        FrameBudgetAlertTier::Elevated
    );
    assert_eq!(
        classify_frame_budget_alert_pure(8_000, 161, 128),
        FrameBudgetAlertTier::Warning
    );
    assert_eq!(
        classify_frame_budget_alert_pure(8_000, 193, 128),
        FrameBudgetAlertTier::Critical
    );
}

#[test]
fn wcag_palettes_ascii_readouts_and_input_validation_guards() {
    for profile in ColorVisionProfile::ALL {
        assert!(profile.as_str().is_ascii());
        assert!(profile.label().is_ascii());
        let tokens = build_accessible_mana_palette(profile).expect("palette");
        assert!(all_shape_glyphs_unique(&tokens));
        let floor = if profile == ColorVisionProfile::HighContrast {
            WCAG_AAA_MIN_CONTRAST_X100
        } else {
            WCAG_AA_MIN_CONTRAST_X100
        };
        for tok in &tokens {
            assert!(tok.symbol.is_ascii());
            assert!(tok.color_name.is_ascii());
            assert!(tok.shape_glyph.is_ascii());
            assert!(tok.hex_rgb.is_ascii());
            assert!(tok.contrast_ratio_x100 >= floor);
        }
    }

    assert!(matches!(
        parse_hex_rgb("BAD"),
        Err(AccessibilityError::InvalidHexColor { .. })
    ));
    assert!(matches!(
        build_arena_telemetry_hud(ColorVisionProfile::Standard, 0, 5),
        Err(TelemetryHudError::InvalidTokenCount { .. })
    ));
    assert!(matches!(
        build_arena_telemetry_hud(
            ColorVisionProfile::Standard,
            MAX_SUPPORTED_TOKEN_COUNT + 1,
            5
        ),
        Err(TelemetryHudError::InvalidTokenCount { .. })
    ));
    assert!(matches!(
        build_arena_telemetry_hud(
            ColorVisionProfile::Standard,
            10,
            MAX_SUPPORTED_HESITATION_SECS + 1
        ),
        Err(TelemetryHudError::InvalidHesitationSecs { .. })
    ));
}

#[test]
fn telemetry_hud_showcase_and_narration_are_ascii_and_deterministic() {
    let r1 = run_arena_telemetry_hud_showcase();
    let r2 = run_arena_telemetry_hud_showcase();
    assert_eq!(r1, r2);
    assert_eq!(r1.digest, r2.digest);
    assert!(r1.hud_lod_telemetry.budget_ok);
    assert!(r1.ecs_budget_telemetry.budget_ok);
    assert_eq!(r1.hud_lod_telemetry.token_count, 1_000);
    assert!(r1.hud_lod_telemetry.estimated_draw_calls <= DEFAULT_MAX_DRAW_CALL_BUDGET);

    for ev in &r1.narration_events {
        assert!(ev.role_label.is_ascii());
        assert!(ev.compact_badge.is_ascii());
        assert!(ev.spoken_text.is_ascii());
    }
}
