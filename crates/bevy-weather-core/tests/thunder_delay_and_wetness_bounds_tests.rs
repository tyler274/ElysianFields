//! Integration tests for pure-integer acoustic thunder crack delay bounds and
//! Silver Palace skin / upper-chest / cleavage / garment dynamic wetness ODE bounds.

use bevy_weather_core::{
    DEFAULT_SPEED_OF_SOUND_M_S, MAX_SPEED_OF_SOUND_M_S, MAX_THUNDER_DISTANCE_M, MAX_WETNESS_BPS,
    MIN_SPEED_OF_SOUND_M_S, WeatherBoundsError, WetnessStepConfig, WetnessZoneSnapshot,
    compute_thunder_delay_ms, compute_thunder_delay_ms_clamped, conservative_runoff_bps,
    dry_step_monotone_bps, speed_of_sound_from_temp_c, step_wetness_ode_bounded,
};

#[test]
fn thunder_delay_bounds_and_temperature_adjusted_speed_of_sound() {
    assert_eq!(speed_of_sound_from_temp_c(20), DEFAULT_SPEED_OF_SOUND_M_S);
    assert_eq!(speed_of_sound_from_temp_c(-1000), 301);
    assert_eq!(speed_of_sound_from_temp_c(1000), 367);
    assert!(speed_of_sound_from_temp_c(-1000) >= MIN_SPEED_OF_SOUND_M_S);
    assert!(speed_of_sound_from_temp_c(1000) <= MAX_SPEED_OF_SOUND_M_S);

    // 343 m at 343 m/s == exactly 1000 ms.
    assert_eq!(compute_thunder_delay_ms(343, 343), Ok(1_000));
    assert_eq!(compute_thunder_delay_ms(0, 343), Ok(0));
    assert_eq!(
        compute_thunder_delay_ms(100, 0),
        Err(WeatherBoundsError::InvalidSpeedOfSound { speed_m_s: 0 })
    );
    assert_eq!(
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 1, 343),
        Err(WeatherBoundsError::DistanceOutOfBounds {
            distance_m: MAX_THUNDER_DISTANCE_M + 1,
        })
    );

    assert_eq!(compute_thunder_delay_ms_clamped(343, 20), 1_000);
    let max_clamped = compute_thunder_delay_ms_clamped(u64::MAX, i32::MIN);
    assert!(max_clamped <= (MAX_THUNDER_DISTANCE_M * 1_000) / MIN_SPEED_OF_SOUND_M_S);
}

#[test]
fn wetness_ode_conserves_mass_saturates_and_dries_monotonically() {
    let bad_cfg = WetnessStepConfig {
        rain_intake_bps: MAX_WETNESS_BPS + 1,
        overhead_shelter_bps: 0,
        runoff_transfer_bps: 500,
        skin_dry_rate_bps: 100,
        garment_dry_rate_bps: 50,
    };
    assert_eq!(
        step_wetness_ode_bounded(WetnessZoneSnapshot::default(), &bad_cfg),
        Err(WeatherBoundsError::WetnessBpsOutOfBounds {
            field: "rain_intake_bps",
            value: MAX_WETNESS_BPS + 1,
        })
    );

    // Runoff conservation check.
    let (src, dst, xfer) = conservative_runoff_bps(3_000, 9_200, 1_500);
    assert_eq!(xfer, 800);
    assert_eq!(src, 2_200);
    assert_eq!(dst, MAX_WETNESS_BPS);
    assert_eq!(src + dst, 3_000 + 9_200);

    // Multi-step rain accumulation + full mass accounting.
    let rain_cfg = WetnessStepConfig {
        rain_intake_bps: 2_000,
        overhead_shelter_bps: 2_500, // 75% exposed -> 1_500 bps effective intake
        runoff_transfer_bps: 1_000,
        skin_dry_rate_bps: 150,
        garment_dry_rate_bps: 40,
    };
    let mut state = WetnessZoneSnapshot::default();
    let mut total_intake = 0u64;
    for _ in 0..10 {
        let (next, intake) = step_wetness_ode_bounded(state, &rain_cfg).expect("rain step");
        total_intake += u64::from(intake);
        assert!(next.skin_upper_chest_bps <= MAX_WETNESS_BPS);
        assert!(next.clavicle_pool_bps <= MAX_WETNESS_BPS);
        assert!(next.cleavage_channel_bps <= MAX_WETNESS_BPS);
        assert!(next.garment_fabric_bps <= MAX_WETNESS_BPS);
        assert_eq!(next.total_accounted_bps(), total_intake);
        state = next;
    }

    // Sheltered drying strictly decreases retained wetness monotonically.
    let dry_cfg = WetnessStepConfig {
        rain_intake_bps: 0,
        overhead_shelter_bps: MAX_WETNESS_BPS,
        runoff_transfer_bps: 500,
        skin_dry_rate_bps: 400,
        garment_dry_rate_bps: 100,
    };
    let mut prev_retained = state.total_retained_bps();
    for _ in 0..20 {
        let (next, intake) = step_wetness_ode_bounded(state, &dry_cfg).expect("dry step");
        assert_eq!(intake, 0);
        assert!(next.total_retained_bps() <= prev_retained);
        assert_eq!(next.total_accounted_bps(), total_intake);
        prev_retained = next.total_retained_bps();
        state = next;
    }

    let (dried, evap) = dry_step_monotone_bps(250, 400);
    assert_eq!((dried, evap), (0, 250));
}
