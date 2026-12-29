#![forbid(unsafe_code)]
//! Security, overflow, finiteness, and invariant audit tests for
//! `ef-purple-team-audit`.

use ef_purple_team_audit::kani_proofs::exact_binom_u64;
use ef_purple_team_audit::{
    KANI_HARNESS_COUNT, WEATHER_AUDIO_KANI_HARNESS_COUNT, check_reduced_motion_flash_caps,
    check_thunder_delay_monotone, checked_wav_total_len, compute_latency_stats_us,
    model_hypergeom_bounds_u8, model_pan_gains_are_bounded, run_purple_team_model_summary,
};

#[test]
fn compute_latency_stats_handles_empty_single_and_u128_max_without_overflow() {
    let empty = compute_latency_stats_us(Vec::new());
    assert_eq!(empty.samples, 0);
    assert_eq!(empty.mean_us, 0.0);

    let single = compute_latency_stats_us(vec![2_500]);
    assert_eq!(single.samples, 1);
    assert_eq!(single.min_us, 2.5);
    assert_eq!(single.max_us, 2.5);
    assert_eq!(single.mean_us, 2.5);

    let saturated = compute_latency_stats_us(vec![u128::MAX, u128::MAX]);
    assert_eq!(saturated.samples, 2);
    assert!(saturated.min_us.is_finite());
    assert!(saturated.max_us.is_finite());
    assert!(saturated.mean_us.is_finite());
}

#[test]
fn binomial_hypergeom_and_wav_len_handle_max_integer_boundaries() {
    assert_eq!(exact_binom_u64(0, 0), 1);
    assert_eq!(exact_binom_u64(5, 6), 0);
    assert_eq!(exact_binom_u64(12, 6), 924);
    let _ = exact_binom_u64(u8::MAX, 127);

    assert!(model_hypergeom_bounds_u8(
        u8::MAX,
        u8::MAX,
        u8::MAX,
        u8::MAX
    ));
    assert!(model_hypergeom_bounds_u8(u8::MAX, 6, 6, 3));
    assert!(checked_wav_total_len(u32::MAX - 35).is_none());
    assert!(checked_wav_total_len(u32::MAX).is_none());
}

#[test]
fn extreme_f32_safety_models_and_summary_hold() {
    let extremes = [
        0.0_f32,
        -0.0,
        -1.0,
        1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MIN,
        f32::MAX,
    ];
    for x in extremes {
        assert!(model_pan_gains_are_bounded(x));
        assert!(check_reduced_motion_flash_caps(x, x, x));
        assert!(check_thunder_delay_monotone(x, -x));
    }

    let summary = run_purple_team_model_summary();
    assert_eq!(summary.kani_harness_count, KANI_HARNESS_COUNT);
    assert_eq!(WEATHER_AUDIO_KANI_HARNESS_COUNT, 6);
    assert!(summary.all_model_checks_passed);
    assert_eq!(summary.model_checks_passed, summary.model_checks_total);
}
