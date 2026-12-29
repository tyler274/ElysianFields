//! Clean-room E2E tests for dynamic rain wetness ODE accumulation/clamping
//! and `343 m/s` lightning-to-thunder propagation delay invariants.

#![forbid(unsafe_code)]

use bevy_weather_core::{
    CharacterWetnessState, MAX_THUNDER_DISTANCE_M, SPEED_OF_SOUND_MPS, WetnessOdeParams,
    compute_thunder_delay_ms, compute_thunder_delay_ms_clamped, speed_of_sound_from_temp_c,
    thunder_delay_seconds,
};

#[test]
fn g148_wetness_ode_accumulates_dries_and_clamps_extreme_dt() {
    let params = WetnessOdeParams::default();
    let mut state = CharacterWetnessState::default();
    assert!(state.is_finite_and_bounded());

    let initial_moisture = state.total_moisture();
    for _ in 0..40 {
        state.step(0.1, 1.0, 0.05, &params);
        assert!(state.is_finite_and_bounded());
    }
    let soaked_moisture = state.total_moisture();
    assert!(
        soaked_moisture > initial_moisture,
        "rain failed to accumulate moisture: {soaked_moisture} <= {initial_moisture}"
    );

    // Drying phase monotonically decreases moisture and stays strictly finite & bounded.
    let mut prev_moisture = soaked_moisture;
    for _ in 0..20 {
        state.step(0.1, 0.0, 0.4, &params);
        assert!(state.is_finite_and_bounded());
        let cur = state.total_moisture();
        assert!(
            cur <= prev_moisture + 1.0e-5,
            "moisture rose during drying: {cur} > {prev_moisture}"
        );
        prev_moisture = cur;
    }

    // Adversarial dt and rain intensities must keep every channel finite in [0.0, 1.0].
    for &bad_dt in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 1_000.0] {
        for &bad_rain in &[f32::NAN, f32::INFINITY, -2.0, 50.0] {
            state.step(bad_dt, bad_rain, f32::NAN, &params);
            assert!(state.is_finite_and_bounded());
        }
    }
}

#[test]
fn g148_thunder_delay_343_monotonic_and_extreme_safe() {
    assert_eq!(speed_of_sound_from_temp_c(20), 343);
    assert!((SPEED_OF_SOUND_MPS - 343.0).abs() < 1.0e-3);

    // Exact 343 m => 1.0 s (1000 ms).
    let delay_343 = thunder_delay_seconds(343.0);
    assert!((delay_343 - 1.0).abs() < 1.0e-4, "got {delay_343}");
    assert_eq!(compute_thunder_delay_ms(343, 343), Ok(1_000));

    // Monotonic non-decreasing with distance and strictly >= 0.
    let distances = [0.0_f32, 10.0, 100.0, 343.0, 1_000.0, 5_000.0, 20_000.0];
    let mut prev = 0.0_f32;
    for d in distances {
        let cur = thunder_delay_seconds(d);
        assert!(cur.is_finite() && cur >= 0.0);
        assert!(cur >= prev, "non-monotonic thunder delay at {d}m");
        prev = cur;
    }

    // Extreme and non-finite inputs remain finite and non-negative.
    for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -100.0, f32::MAX] {
        let cur = thunder_delay_seconds(bad);
        assert!(
            cur.is_finite() && cur >= 0.0,
            "bad thunder delay for {bad}: {cur}"
        );
    }

    // Integer clamped helper saturates cleanly at MAX_THUNDER_DISTANCE_M.
    let d_max = compute_thunder_delay_ms_clamped(MAX_THUNDER_DISTANCE_M, 20);
    let d_huge = compute_thunder_delay_ms_clamped(u64::MAX, 20);
    assert_eq!(d_max, d_huge);
    assert!(compute_thunder_delay_ms_clamped(0, 20) == 0);
}
