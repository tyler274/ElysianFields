//! G143 QA tests for `bevy-weather-core` thunder crack delay, non-finite
//! cooldown fail-closed handling, wetness ODE film accumulation, and
//! gravity-runoff conservation/clamping.

#![forbid(unsafe_code)]

use bevy_weather_core::{
    CharacterWetnessState, DEFAULT_SPEED_OF_SOUND_M_S, LightningMotionMode, LightningSystemState,
    MAX_SPEED_OF_SOUND_M_S, MAX_THUNDER_DISTANCE_M, MAX_WETNESS_BPS, MIN_SPEED_OF_SOUND_M_S,
    REDUCED_MOTION_MIN_COOLDOWN_S, SPEED_OF_SOUND_MPS, ThunderEvent, WeatherBoundsError,
    WetnessOdeParams, WetnessStepConfig, WetnessZoneSnapshot, compute_thunder_delay_ms,
    compute_thunder_delay_ms_clamped, conservative_runoff_bps, dry_step_monotone_bps,
    speed_of_sound_from_temp_c, step_wetness_ode_bounded, thunder_delay_seconds,
};

#[test]
fn thunder_delay_speed_of_sound_and_extreme_distance_bounds() {
    assert_eq!(speed_of_sound_from_temp_c(i32::MIN), 301);
    assert_eq!(speed_of_sound_from_temp_c(i32::MAX), 367);
    assert_eq!(speed_of_sound_from_temp_c(20), DEFAULT_SPEED_OF_SOUND_M_S);

    assert_eq!(
        compute_thunder_delay_ms(343, DEFAULT_SPEED_OF_SOUND_M_S),
        Ok(1_000)
    );
    assert_eq!(
        compute_thunder_delay_ms(0, DEFAULT_SPEED_OF_SOUND_M_S),
        Ok(0)
    );
    assert!(matches!(
        compute_thunder_delay_ms(100, MIN_SPEED_OF_SOUND_M_S - 1),
        Err(WeatherBoundsError::InvalidSpeedOfSound { .. })
    ));
    assert!(matches!(
        compute_thunder_delay_ms(100, MAX_SPEED_OF_SOUND_M_S + 1),
        Err(WeatherBoundsError::InvalidSpeedOfSound { .. })
    ));
    assert!(matches!(
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 1, DEFAULT_SPEED_OF_SOUND_M_S),
        Err(WeatherBoundsError::DistanceOutOfBounds { .. })
    ));

    let clamped_max = compute_thunder_delay_ms_clamped(u64::MAX, i32::MIN);
    assert_eq!(clamped_max, (MAX_THUNDER_DISTANCE_M * 1_000) / 301);

    // Float thunder delay and strike-position projection stay bounded under NaN/Inf/huge coords.
    assert_eq!(thunder_delay_seconds(f32::NAN), 0.0);
    assert_eq!(thunder_delay_seconds(-100.0), 0.0);
    assert!((thunder_delay_seconds(343.0) - 1.0).abs() < 1.0e-5);
    assert!(
        (thunder_delay_seconds(f32::INFINITY) - (50_000.0 / SPEED_OF_SOUND_MPS)).abs() < 1.0e-4
    );

    let huge =
        ThunderEvent::from_strike_positions(7, [0.0, 0.0, 0.0], [1.0e20, 0.0, 0.0], f32::INFINITY);
    assert!(huge.distance_m.is_finite() && huge.distance_m <= 50_000.0);
    assert!(huge.delay_s.is_finite() && huge.delay_s >= 0.0);
    assert!(huge.peak_intensity.is_finite() && (0.0..=1.0).contains(&huge.peak_intensity));
    assert!(huge.pan.is_finite() && (-1.0..=1.0).contains(&huge.pan));
}

#[test]
fn non_finite_lightning_cooldown_resets_safely_in_step_and_trigger() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut state = LightningSystemState::new(LightningMotionMode::ReducedMotion, 42);
        state.cooldown_remaining_s = bad;
        assert!(
            state
                .trigger_strike([0.0, 200.0, 0.0], [10.0, 0.0, 0.0], 1.0)
                .is_none()
        );
        assert_eq!(state.cooldown_remaining_s, REDUCED_MOTION_MIN_COOLDOWN_S);

        // Regression guard: step() must also reset NEG_INFINITY / INFINITY to min cooldown.
        state.cooldown_remaining_s = bad;
        state.trigger_accumulator = 2.0;
        let (_sample, thunder) = state.step(0.05, 5.0);
        assert!(thunder.is_none());
        assert!(state.cooldown_remaining_s.is_finite());
        assert!(state.cooldown_remaining_s >= REDUCED_MOTION_MIN_COOLDOWN_S - 0.05 - 1.0e-5);
    }
}

#[test]
fn wetness_ode_accumulation_shelter_and_integer_runoff_conservation() {
    let params = WetnessOdeParams::default();
    let mut exposed = CharacterWetnessState::dry();
    let mut sheltered = CharacterWetnessState::dry().with_shelter(1.0);

    for _ in 0..40 {
        exposed.step(0.1, 1.0, 0.25, &params);
        sheltered.step(0.1, 1.0, 0.25, &params);
    }
    assert!(exposed.is_finite_and_bounded());
    assert!(sheltered.is_finite_and_bounded());
    assert!(exposed.shoulder_wetness > sheltered.shoulder_wetness);
    assert!(exposed.clavicle_pool > 0.0);
    assert!(exposed.cleavage_channel_flux > 0.0);
    assert!(exposed.bodice_wicking_level > 0.0);

    // Non-finite step inputs never poison wetness state.
    exposed.step(f32::NAN, f32::INFINITY, f32::NEG_INFINITY, &params);
    assert!(exposed.is_finite_and_bounded());

    // Integer runoff conservation and monotonic drying bounds.
    let (s1, d1, moved) = conservative_runoff_bps(12_000, 9_200, 5_000);
    assert_eq!(moved, 800);
    assert_eq!(s1, 9_200);
    assert_eq!(d1, MAX_WETNESS_BPS);
    assert_eq!(s1 + d1, MAX_WETNESS_BPS + 9_200);

    let (dried, evap) = dry_step_monotone_bps(12_500, 1_500);
    assert_eq!(dried + evap, MAX_WETNESS_BPS);

    let cfg = WetnessStepConfig {
        rain_intake_bps: 3_000,
        overhead_shelter_bps: 2_500,
        runoff_transfer_bps: 1_200,
        skin_dry_rate_bps: 400,
        garment_dry_rate_bps: 150,
    };
    let start = WetnessZoneSnapshot::default();
    let (next, intake) = step_wetness_ode_bounded(start, &cfg).expect("valid config");
    assert_eq!(intake, 2_250);
    assert_eq!(next.total_accounted_bps(), u64::from(intake));
}
