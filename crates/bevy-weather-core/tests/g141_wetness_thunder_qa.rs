#![forbid(unsafe_code)]

//! G141 QA verifying rain wetness accumulation/drainage/shelter invariants,
//! mass conservation, and speed-of-sound lightning-to-thunder delay bounds across
//! both float and pure-integer APIs.

use bevy_weather_core::{
    CharacterWetnessState, DEFAULT_SPEED_OF_SOUND_M_S, MAX_SPEED_OF_SOUND_M_S,
    MAX_THUNDER_DISTANCE_M, MAX_WETNESS_BPS, MIN_SPEED_OF_SOUND_M_S, SPEED_OF_SOUND_MPS,
    ThunderEvent, WeatherBoundsError, WetnessOdeParams, WetnessStepConfig, WetnessZoneSnapshot,
    compute_thunder_delay_ms, compute_thunder_delay_ms_clamped, conservative_runoff_bps,
    dry_step_monotone_bps, effective_rain_intake, speed_of_sound_from_temp_c,
    step_wetness_ode_bounded, thunder_delay_seconds,
};

#[test]
fn wetness_accumulation_shelter_evaporation_and_differential_drying() {
    let params = WetnessOdeParams::default();
    let mut state = CharacterWetnessState::dry();
    assert!(state.is_finite_and_bounded());

    // Open-sky rain saturates skin, clavicle pool, cleavage channel, and garment fabric.
    for _ in 0..80 {
        state.step(0.1, 1.0, 0.2, &params);
        assert!(state.is_finite_and_bounded());
    }
    assert!(state.shoulder_wetness > 0.05);
    assert!(state.bodice_wicking_level > 0.05);
    assert!(state.ground_puddle_wetness > 0.1);
    assert_eq!(effective_rain_intake(1.0, 1.0), 0.0);

    // Stepping under full shelter (sky_occlusion == 1.0) halts rain intake but still dries,
    // and porous bodice fabric dries slower than exposed surface skin.
    state = state.with_shelter(1.0);
    let skin_before = state.upper_chest_wetness;
    let fabric_before = state.bodice_wicking_level;
    let total_before = state.total_moisture();
    for _ in 0..40 {
        state.step(0.1, 1.0, 1.0, &params);
        assert!(state.is_finite_and_bounded());
    }
    assert!(state.total_moisture() < total_before);
    let skin_ratio = state.upper_chest_wetness / skin_before.max(1.0e-5);
    let fabric_ratio = state.bodice_wicking_level / fabric_before.max(1.0e-5);
    assert!(fabric_ratio > skin_ratio);

    // Non-finite / negative inputs sanitize cleanly without NaN/Inf propagation.
    state.step(f32::NAN, f32::INFINITY, -5.0, &params);
    assert!(state.is_finite_and_bounded());
    state.step(-1.0, f32::NEG_INFINITY, f32::NAN, &params);
    assert!(state.is_finite_and_bounded());
}

#[test]
fn integer_wetness_ode_conserves_total_mass_and_rejects_out_of_range_bps() {
    let mut snap = WetnessZoneSnapshot::default();
    let cfg = WetnessStepConfig {
        rain_intake_bps: 3_500,
        overhead_shelter_bps: 2_000,
        runoff_transfer_bps: 1_500,
        skin_dry_rate_bps: 400,
        garment_dry_rate_bps: 100,
    };
    let mut total_intake = 0_u64;
    for _ in 0..50 {
        let (next, intake) = step_wetness_ode_bounded(snap, &cfg).expect("valid step");
        total_intake = total_intake.saturating_add(u64::from(intake));
        assert!(next.skin_upper_chest_bps <= MAX_WETNESS_BPS);
        assert!(next.clavicle_pool_bps <= MAX_WETNESS_BPS);
        assert!(next.cleavage_channel_bps <= MAX_WETNESS_BPS);
        assert!(next.garment_fabric_bps <= MAX_WETNESS_BPS);
        assert_eq!(next.total_accounted_bps(), total_intake);
        snap = next;
    }

    let (src, dst, moved) = conservative_runoff_bps(MAX_WETNESS_BPS + 50, 9_500, 1_000);
    assert_eq!((src, dst, moved), (9_500, 10_000, 500));

    let (rem, evap) = dry_step_monotone_bps(MAX_WETNESS_BPS + 10, 2_500);
    assert_eq!((rem, evap), (7_500, 2_500));

    let bad_cfg = WetnessStepConfig {
        rain_intake_bps: MAX_WETNESS_BPS + 1,
        ..cfg
    };
    assert_eq!(
        step_wetness_ode_bounded(snap, &bad_cfg),
        Err(WeatherBoundsError::WetnessBpsOutOfBounds {
            field: "rain_intake_bps",
            value: MAX_WETNESS_BPS + 1,
        })
    );
}

#[test]
fn thunder_delay_speed_of_sound_matches_across_float_and_integer_apis() {
    assert!((SPEED_OF_SOUND_MPS - 343.0).abs() < f32::EPSILON);
    assert_eq!(DEFAULT_SPEED_OF_SOUND_M_S, 343);

    // Near, nominal, and horizon distances.
    assert_eq!(thunder_delay_seconds(0.0), 0.0);
    assert_eq!(compute_thunder_delay_ms(0, 343), Ok(0));
    assert_eq!(compute_thunder_delay_ms(343, 343), Ok(1_000));
    assert!((thunder_delay_seconds(343.0) - 1.0).abs() < 1.0e-5);
    assert_eq!(
        thunder_delay_seconds(MAX_THUNDER_DISTANCE_M as f32 * 2.0),
        thunder_delay_seconds(MAX_THUNDER_DISTANCE_M as f32)
    );

    // Non-finite and negative float distances clamp safely to 0.0.
    for bad in [-10.0_f32, f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
        let d = thunder_delay_seconds(bad);
        assert!(d.is_finite() && d >= 0.0);
    }

    // Extreme finite strike position: must saturate to the 50 km horizon instead of 0.0 m.
    let event = ThunderEvent::from_strike_positions(1, [0.0, 0.0, 0.0], [1.0e20, 0.0, 0.0], 1.0);
    assert_eq!(event.distance_m, MAX_THUNDER_DISTANCE_M as f32);
    assert!((event.delay_s - thunder_delay_seconds(MAX_THUNDER_DISTANCE_M as f32)).abs() < 1.0e-5);
    assert!(event.peak_intensity.is_finite() && (0.0..=1.0).contains(&event.peak_intensity));
    assert!((event.pan - 1.0).abs() < 1.0e-5);

    // Opposite-sign f32::MAX delta must also saturate cleanly to the 50 km horizon.
    let extreme =
        ThunderEvent::from_strike_positions(2, [f32::MIN, 0.0, 0.0], [f32::MAX, 0.0, 0.0], 1.0);
    assert_eq!(extreme.distance_m, MAX_THUNDER_DISTANCE_M as f32);
    assert_eq!(
        extreme.delay_s,
        thunder_delay_seconds(MAX_THUNDER_DISTANCE_M as f32)
    );
    assert!((extreme.pan - 1.0).abs() < 1.0e-5);

    // Non-finite strike position sanitizes through clamp_finite(NaN, -100_000, 100_000) -> -100_000,
    // which yields finite horizon-clamped distance and unit pan.
    let nan_event =
        ThunderEvent::from_strike_positions(3, [0.0, 0.0, 0.0], [f32::NAN, 0.0, 0.0], 1.0);
    assert_eq!(nan_event.distance_m, MAX_THUNDER_DISTANCE_M as f32);
    assert_eq!(
        nan_event.delay_s,
        thunder_delay_seconds(MAX_THUNDER_DISTANCE_M as f32)
    );
    assert!((nan_event.pan + 1.0).abs() < 1.0e-5);

    // Checked integer error guards & clamped temperature-adjusted overflow safety.
    assert_eq!(
        compute_thunder_delay_ms(1_000, MIN_SPEED_OF_SOUND_M_S - 1),
        Err(WeatherBoundsError::InvalidSpeedOfSound {
            speed_m_s: MIN_SPEED_OF_SOUND_M_S - 1,
        })
    );
    assert_eq!(
        compute_thunder_delay_ms(1_000, MAX_SPEED_OF_SOUND_M_S + 1),
        Err(WeatherBoundsError::InvalidSpeedOfSound {
            speed_m_s: MAX_SPEED_OF_SOUND_M_S + 1,
        })
    );
    assert_eq!(
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 1, DEFAULT_SPEED_OF_SOUND_M_S),
        Err(WeatherBoundsError::DistanceOutOfBounds {
            distance_m: MAX_THUNDER_DISTANCE_M + 1,
        })
    );
    let max_speed = speed_of_sound_from_temp_c(i32::MAX);
    let min_speed = speed_of_sound_from_temp_c(i32::MIN);
    assert!((MIN_SPEED_OF_SOUND_M_S..=MAX_SPEED_OF_SOUND_M_S).contains(&min_speed));
    assert!((MIN_SPEED_OF_SOUND_M_S..=MAX_SPEED_OF_SOUND_M_S).contains(&max_speed));
    assert!(min_speed <= max_speed);

    let cold_delay = compute_thunder_delay_ms_clamped(u64::MAX, i32::MIN);
    let hot_delay = compute_thunder_delay_ms_clamped(u64::MAX, i32::MAX);
    assert!(cold_delay >= hot_delay);
    assert_eq!(
        cold_delay,
        compute_thunder_delay_ms_clamped(MAX_THUNDER_DISTANCE_M, -50)
    );
}
