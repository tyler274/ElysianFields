//! G140 QA verification suite for `ef-purple-team-audit`.
//!
//! Covers security finding severity/classification ordering, pure-ASCII and
//! remediation schema checks, fail-closed model invariants across weather/audio
//! and rule-0 boundaries, latency percentile statistics edge cases, and
//! deterministic JSON round-trip parity.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_purple_team_audit::{
    AuditFinding, AuditSeverity, BAN_FLAG_DISABLE, BAN_FLAG_HOUSE, BAN_FLAG_STANDARD,
    BAN_FLAG_UNBANNED, KANI_HARNESS_COUNT, LatencyStatsUs, MirrorLightningMode,
    MirrorLightningPhase, MirrorWeatherParameters, MirrorWetnessOdeParams, MirrorWetnessState,
    PurpleTeamAuditSummary, REDUCED_MOTION_MAX_FLASH_DELTA, REDUCED_MOTION_MAX_FLASH_LEVEL,
    WAV_HEADER_BYTES, WEATHER_AUDIO_KANI_HARNESS_COUNT, check_real_audio_safety_bounds,
    check_real_doppler_bounds, check_real_fdn_feedback_gain, check_reduced_motion_flash_caps,
    check_thunder_delay_monotone, check_wetness_ode_step_bounds, checked_wav_total_len,
    closed_visibility_non_leaking, compute_latency_stats_us, hypergeom_domain_is_valid,
    mirror_clamp_finite, mirror_conservative_flux_transfer, mirror_effective_rain_intake,
    mirror_evaluate_flash_envelope, mirror_thunder_delay_seconds, model_hypergeom_bounds_u8,
    model_pan_gains_are_bounded, project_visibility_record, rule0_card_is_banned_flags,
    run_purple_team_model_summary, weather_audio_findings,
};

#[test]
fn qa_audit_severity_ordering_and_findings_catalog_integrity() {
    assert!(AuditSeverity::Info < AuditSeverity::Low);
    assert!(AuditSeverity::Low < AuditSeverity::Medium);
    assert!(AuditSeverity::Medium < AuditSeverity::High);

    for (sev, expected_json) in [
        (AuditSeverity::Info, "\"info\""),
        (AuditSeverity::Low, "\"low\""),
        (AuditSeverity::Medium, "\"medium\""),
        (AuditSeverity::High, "\"high\""),
    ] {
        let encoded = serde_json::to_string(&sev).expect("serialize severity");
        assert_eq!(encoded, expected_json);
        let decoded: AuditSeverity = serde_json::from_str(&encoded).expect("deserialize severity");
        assert_eq!(decoded, sev);
    }

    let findings = weather_audio_findings();
    assert_eq!(findings.len(), 9);
    let mut seen_ids = BTreeSet::new();
    let mut remediation_count = 0usize;
    for finding in &findings {
        assert!(seen_ids.insert(finding.id.as_str()));
        assert!(finding.id.starts_with("PT-W"));
        assert!(!finding.target.trim().is_empty());
        assert!(!finding.summary.trim().is_empty());
        assert!(finding.id.is_ascii());
        assert!(finding.target.is_ascii());
        assert!(finding.summary.is_ascii());
        if finding.remediation_required {
            remediation_count += 1;
            assert!(finding.severity >= AuditSeverity::Low);
        }
        let json = serde_json::to_string(finding).expect("serialize finding");
        let back: AuditFinding = serde_json::from_str(&json).expect("deserialize finding");
        assert_eq!(&back, finding);
    }
    assert_eq!(remediation_count, 7);
    assert_eq!(findings, weather_audio_findings());
}

#[test]
fn qa_fail_closed_model_invariants_and_boundary_checks() {
    // Rule-0 precedence: house ban overrides disable/unban/standard in all combinations.
    assert!(rule0_card_is_banned_flags(BAN_FLAG_HOUSE));
    assert!(rule0_card_is_banned_flags(
        BAN_FLAG_HOUSE | BAN_FLAG_DISABLE | BAN_FLAG_UNBANNED | BAN_FLAG_STANDARD
    ));
    assert!(!rule0_card_is_banned_flags(0));
    assert!(rule0_card_is_banned_flags(BAN_FLAG_STANDARD));
    assert!(!rule0_card_is_banned_flags(
        BAN_FLAG_STANDARD | BAN_FLAG_DISABLE
    ));
    assert!(!rule0_card_is_banned_flags(
        BAN_FLAG_STANDARD | BAN_FLAG_UNBANNED
    ));

    // Visibility projection never copies hidden arrays when closed.
    assert!(closed_visibility_non_leaking(
        [1, 2, 3, 4],
        [5, 6, 7, 8],
        [9, 10],
        [0xFE, 0xED],
    ));
    let closed_proj = project_visibility_record(true, 20, 3, [1; 4], [2; 4], [3; 2], [0xCA, 0xFE]);
    assert!(closed_proj.is_closed);
    assert_eq!(closed_proj.exposed_decklist, [0, 0]);
    let open_proj = project_visibility_record(false, 20, 3, [1; 4], [2; 4], [3; 2], [0xCA, 0xFE]);
    assert!(!open_proj.is_closed);
    assert_eq!(open_proj.exposed_decklist, [0xCA, 0xFE]);

    // Hypergeometric domain boundaries including clamping above pop_n=12.
    assert!(hypergeom_domain_is_valid(10, 4, 3, 2));
    assert!(!hypergeom_domain_is_valid(10, 11, 3, 2));
    assert!(!hypergeom_domain_is_valid(10, 4, 11, 2));
    assert!(!hypergeom_domain_is_valid(10, 4, 3, 4));
    assert!(!hypergeom_domain_is_valid(10, 2, 9, 0));
    assert!(model_hypergeom_bounds_u8(u8::MAX, 5, 4, 2));
    assert!(model_hypergeom_bounds_u8(
        u8::MAX,
        u8::MAX,
        u8::MAX,
        u8::MAX
    ));

    // Pan sanitizer & WAV total length overflow boundaries.
    for raw in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MIN,
        f32::MAX,
        -2.5,
        2.5,
    ] {
        assert!(model_pan_gains_are_bounded(raw));
    }
    assert_eq!(checked_wav_total_len(0), Some(WAV_HEADER_BYTES));
    assert_eq!(checked_wav_total_len(u32::MAX - 35), None);
    assert_eq!(checked_wav_total_len(u32::MAX), None);
    assert!(checked_wav_total_len(u32::MAX - 36).is_some());
}

#[test]
fn qa_weather_and_real_audio_safety_mirror_bounds() {
    // Non-finite clamps map safely to lower bound; finite values clamp inside [lo, hi].
    assert_eq!(mirror_clamp_finite(f32::NAN, 0.2, 1.0), 0.2);
    assert_eq!(mirror_clamp_finite(f32::NEG_INFINITY, 0.2, 1.0), 0.2);
    assert_eq!(mirror_clamp_finite(f32::INFINITY, 0.2, 1.0), 0.2);
    assert_eq!(mirror_clamp_finite(5.0, 0.2, 1.0), 1.0);
    assert_eq!(mirror_clamp_finite(0.5, 0.2, 1.0), 0.5);

    // Rain intake & conservative flux transfer never create/destroy mass or escape [0, 1].
    assert_eq!(mirror_effective_rain_intake(1.0, 1.0), 0.0);
    assert_eq!(mirror_effective_rain_intake(f32::NAN, 0.0), 0.0);
    assert_eq!(mirror_effective_rain_intake(1.0, f32::NAN), 1.0);

    let (ns, nd, flow) = mirror_conservative_flux_transfer(0.6, 0.9, 4.0, 0.25);
    assert!((0.0..=1.0).contains(&ns));
    assert!((0.0..=1.0).contains(&nd));
    assert!((0.0..=0.1 + 1.0e-6).contains(&flow));
    assert!(((ns + nd) - 1.5).abs() < 1.0e-5);

    // Weather parameter sanitization and lerp clamp out-of-range inputs.
    let raw_p = MirrorWeatherParameters {
        rain_intensity: f32::NAN,
        snow_intensity: -5.0,
        ash_intensity: 9.0,
        fog_density: f32::INFINITY,
        ambient_lux: 500_000.0,
        lightning_rate_hz: 99.0,
        wetness_target: -1.0,
        drying_rate: 50.0,
    };
    let sat = raw_p.sanitized();
    assert!(sat.is_finite_and_bounded());
    assert!(sat.lerp(raw_p, f32::NAN).is_finite_and_bounded());

    // Reduced-motion flash sample caps across Idle exit and ReturnStroke peak.
    let peak = mirror_evaluate_flash_envelope(0.15, 0.0, MirrorLightningMode::ReducedMotion, 1.0);
    assert_eq!(peak.phase, MirrorLightningPhase::ReturnStroke);
    assert!(peak.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-6);
    assert!(peak.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6);
    assert!(peak.clamped_by_reduced_motion);
    assert!(check_reduced_motion_flash_caps(0.15, 0.0, 1.0));
    assert!(check_reduced_motion_flash_caps(10.0, 0.35, 0.0));

    // Thunder delay monotonicity, wetness ODE bounds, and real audio DSP guards.
    assert!(check_thunder_delay_monotone(0.0, 50_000.0));
    assert_eq!(mirror_thunder_delay_seconds(-50.0), 0.0);
    assert!(check_wetness_ode_step_bounds(
        MirrorWetnessState::dry(),
        0.1,
        1.0,
        0.2,
    ));
    let mut wet = MirrorWetnessState::dry();
    wet.step(0.0, 1.0, 1.0, &MirrorWetnessOdeParams::default());
    assert!(wet.is_finite_and_bounded());

    assert!(check_real_doppler_bounds(5.0, 500.0, -500.0));
    assert!(check_real_audio_safety_bounds(0.8, 0.6, 25.0, 0.9, 10.0));
    assert!(check_real_fdn_feedback_gain(0.02, 5.0));
}

#[test]
fn qa_latency_stats_and_deterministic_summary_round_trip() {
    // Empty input yields zeroed stats.
    let empty = compute_latency_stats_us(Vec::new());
    assert_eq!(empty.samples, 0);
    assert_eq!(empty.min_us, 0.0);
    assert_eq!(empty.p50_us, 0.0);
    assert_eq!(empty.p95_us, 0.0);
    assert_eq!(empty.p99_us, 0.0);
    assert_eq!(empty.max_us, 0.0);
    assert_eq!(empty.mean_us, 0.0);

    // Single sample sets all stats identically.
    let single = compute_latency_stats_us(vec![2_500]);
    assert_eq!(single.samples, 1);
    assert!((single.min_us - 2.5).abs() < 1.0e-9);
    assert!((single.p50_us - 2.5).abs() < 1.0e-9);
    assert!((single.p95_us - 2.5).abs() < 1.0e-9);
    assert!((single.p99_us - 2.5).abs() < 1.0e-9);
    assert!((single.max_us - 2.5).abs() < 1.0e-9);
    assert!((single.mean_us - 2.5).abs() < 1.0e-9);

    // Order-independent percentile calculation + JSON round-trip.
    let stats_a = compute_latency_stats_us(vec![5_000, 1_000, 4_000, 2_000, 3_000]);
    let stats_b = compute_latency_stats_us(vec![1_000, 2_000, 3_000, 4_000, 5_000]);
    assert_eq!(stats_a, stats_b);
    assert!((stats_a.min_us - 1.0).abs() < 1.0e-9);
    assert!((stats_a.p50_us - 3.0).abs() < 1.0e-9);
    assert!((stats_a.max_us - 5.0).abs() < 1.0e-9);
    assert!((stats_a.mean_us - 3.0).abs() < 1.0e-9);
    let stats_json = serde_json::to_string(&stats_a).expect("serialize stats");
    let stats_back: LatencyStatsUs = serde_json::from_str(&stats_json).expect("deserialize stats");
    assert_eq!(stats_back, stats_a);

    // Deterministic summary parity and JSON round-trip.
    let s1 = run_purple_team_model_summary();
    let s2 = run_purple_team_model_summary();
    assert_eq!(s1, s2);
    assert_eq!(s1.kani_harness_count, KANI_HARNESS_COUNT);
    assert_eq!(WEATHER_AUDIO_KANI_HARNESS_COUNT, 6);
    assert!(s1.all_model_checks_passed);
    assert_eq!(s1.model_checks_passed, s1.model_checks_total);

    let json_1 = serde_json::to_string(&s1).expect("serialize summary");
    let json_2 = serde_json::to_string(&s2).expect("serialize summary");
    assert_eq!(json_1, json_2);
    let decoded: PurpleTeamAuditSummary =
        serde_json::from_str(&json_1).expect("deserialize summary");
    assert_eq!(decoded, s1);
}
