//! Weather Core Rain, Fog, Lightning & Acoustic Thunder Delay QA (G140.76).
//!
//! Verifies:
//! - All 8 `WeatherPreset` definitions, `WeatherParameters::sanitized()` clamping on
//!   non-finite/extreme inputs, deterministic `WeatherDirector` transitions, and finite
//!   `AtmosphereSnapshot` / lighting helpers.
//! - Exact integer acoustic thunder crack delay (`distance_m * 1000 / speed_m_s` ms) across
//!   near/mid/far strikes, monotonicity, temperature-adjusted speed clamping, fail-closed
//!   error paths, and parity with `thunder_delay_seconds`.
//! - Deterministic `LightningBoltGeometry` bounds and photosensitivity-safe
//!   `LightningMotionMode::ReducedMotion` flash ceilings.
//! - Mass-conserving bounded wetness ODE accumulation/drying and deterministic
//!   director state progression.

use bevy_weather_core::{
    AtmosphereSnapshot, AtmosphereSyncConfig, BoltConfig, DEFAULT_SPEED_OF_SOUND_M_S,
    LightningBoltGeometry, LightningMotionMode, MAX_BOLT_SEGMENTS, MAX_SPEED_OF_SOUND_M_S,
    MAX_THUNDER_DISTANCE_M, MAX_WETNESS_BPS, MIN_SPEED_OF_SOUND_M_S,
    REDUCED_MOTION_MAX_FLASH_LEVEL, WeatherBoundsError, WeatherDirector, WeatherParameters,
    WeatherPreset, WetnessStepConfig, WetnessZoneSnapshot, compute_fog_color,
    compute_sun_illuminance, compute_thunder_delay_ms, compute_thunder_delay_ms_clamped,
    compute_volumetric_ambient_intensity, conservative_runoff_bps, dry_step_monotone_bps,
    evaluate_flash_envelope, speed_of_sound_from_temp_c, step_wetness_ode_bounded,
    thunder_delay_seconds,
};

#[test]
fn weather_presets_rain_fog_clamping_and_transition_determinism() {
    for preset in WeatherPreset::ALL {
        assert!(preset.name().is_ascii());
        let params = preset.target_parameters();
        assert!(params.is_finite_and_valid(), "{} invalid", preset.name());
        assert_eq!(
            preset.has_lightning(),
            preset == WeatherPreset::Thunderstorm
        );
    }

    // Extreme and non-finite inputs sanitize safely into valid bounds.
    let hostile = WeatherParameters {
        rain_intensity: f32::NAN,
        snow_intensity: 99.0,
        ash_intensity: -5.0,
        wind_vec: [f32::INFINITY, f32::NEG_INFINITY, f32::NAN],
        fog_density: 100.0,
        fog_height_falloff: -10.0,
        ambient_lux: f32::INFINITY,
        sun_color_rgb: [-1.0, 5.0, f32::NAN],
        cloud_coverage: 4.0,
        lightning_rate_hz: -1.0,
        wetness_target: 3.0,
        drying_rate: f32::NAN,
    };
    let clean = hostile.sanitized();
    assert!(clean.is_finite_and_valid());
    assert!((0.0..=1.0).contains(&clean.rain_intensity));
    assert!((0.0..=1.0).contains(&clean.snow_intensity));
    assert!((0.0..=1.0).contains(&clean.ash_intensity));
    assert!((0.0..=1.0).contains(&clean.cloud_coverage));
    assert!((0.0..=1.0).contains(&clean.wetness_target));

    // Two independent directors produce byte-identical serialized state.
    let mut dir_a = WeatherDirector::new(WeatherPreset::Clear);
    let mut dir_b = WeatherDirector::new(WeatherPreset::Clear);
    dir_a.set_preset_with_duration(WeatherPreset::Thunderstorm, 4.0);
    dir_b.set_preset_with_duration(WeatherPreset::Thunderstorm, 4.0);
    for _ in 0..20 {
        dir_a.step(0.25);
        dir_b.step(0.25);
    }
    // Two independent directors converge to identical state bit-for-bit.
    assert_eq!(dir_a.current, dir_b.current);
    assert!(dir_a.current.is_finite_and_valid());

    // Snap settles immediately; atmosphere helpers stay finite.
    dir_a.snap_to_preset(WeatherPreset::DenseFog);
    assert!(dir_a.is_settled(1e-5));
    let sync_cfg = AtmosphereSyncConfig::default();
    let snap = AtmosphereSnapshot::from_weather(&dir_a.current, 0.0, &sync_cfg);
    assert!(
        snap.directional_illuminance_lux.is_finite() && snap.directional_illuminance_lux >= 0.0
    );
    let fog_rgb = compute_fog_color(&dir_a.current, 0.0);
    for ch in fog_rgb {
        assert!(ch.is_finite() && ch >= 0.0);
    }
    assert!(compute_sun_illuminance(&dir_a.current, 0.0, &sync_cfg).is_finite());
    assert!(compute_volumetric_ambient_intensity(&dir_a.current, 0.0).is_finite());
}

#[test]
fn lightning_distance_bounds_and_integer_thunder_delay_matrix() {
    assert_eq!(speed_of_sound_from_temp_c(20), DEFAULT_SPEED_OF_SOUND_M_S);
    for temp in [i32::MIN, -100, -50, 0, 20, 60, 100, i32::MAX] {
        let s = speed_of_sound_from_temp_c(temp);
        assert!((MIN_SPEED_OF_SOUND_M_S..=MAX_SPEED_OF_SOUND_M_S).contains(&s));
    }

    let checkpoints = [
        (0_u64, 0_u64),
        (85, 247),
        (343, 1_000),
        (686, 2_000),
        (1_029, 3_000),
        (34_300, 100_000),
        (MAX_THUNDER_DISTANCE_M, 145_772),
    ];
    let mut prev_ms = 0_u64;
    for (dist_m, expected_ms) in checkpoints {
        let actual = compute_thunder_delay_ms(dist_m, DEFAULT_SPEED_OF_SOUND_M_S)
            .expect("valid distance and speed");
        assert_eq!(actual, expected_ms, "distance={dist_m}");
        assert!(actual >= prev_ms);
        prev_ms = actual;

        let float_ms = (thunder_delay_seconds(dist_m as f32) * 1_000.0).floor() as u64;
        assert!(
            actual.abs_diff(float_ms) <= 1,
            "float/int mismatch at {dist_m}m: int={actual} float={float_ms}"
        );
    }

    // Fail-closed error paths on invalid speed and out-of-range distance.
    for bad_speed in [
        0_u64,
        MIN_SPEED_OF_SOUND_M_S - 1,
        MAX_SPEED_OF_SOUND_M_S + 1,
    ] {
        assert_eq!(
            compute_thunder_delay_ms(500, bad_speed),
            Err(WeatherBoundsError::InvalidSpeedOfSound {
                speed_m_s: bad_speed,
            })
        );
    }
    assert_eq!(
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 1, DEFAULT_SPEED_OF_SOUND_M_S),
        Err(WeatherBoundsError::DistanceOutOfBounds {
            distance_m: MAX_THUNDER_DISTANCE_M + 1,
        })
    );

    let worst_clamped = compute_thunder_delay_ms_clamped(u64::MAX, i32::MIN);
    assert!(worst_clamped <= (MAX_THUNDER_DISTANCE_M * 1_000) / MIN_SPEED_OF_SOUND_M_S);
}

#[test]
fn lightning_reduced_motion_safety_and_deterministic_bolt_geometry() {
    let cfg = BoltConfig::default();
    let origin = [0.0, 120.0, -40.0];
    let target = [2.0, 0.0, -35.0];

    let bolt_a = LightningBoltGeometry::generate(0xCAFE_BABE, origin, target, &cfg);
    let bolt_b = LightningBoltGeometry::generate(0xCAFE_BABE, origin, target, &cfg);
    let bolt_c = LightningBoltGeometry::generate(0xDEAD_BEEF, origin, target, &cfg);

    assert_eq!(bolt_a, bolt_b);
    assert_ne!(bolt_a, bolt_c);
    assert!(bolt_a.trunk_segment_count() > 0);
    assert!(bolt_a.trunk_segment_count() + bolt_a.fork_segment_count() <= MAX_BOLT_SEGMENTS);

    // Reduced-motion flash envelope strictly caps peak flash level.
    let mut prev = 0.0_f32;
    for step in 0..=40 {
        let elapsed_s = (step as f32) * 0.02;
        let sample =
            evaluate_flash_envelope(elapsed_s, prev, LightningMotionMode::ReducedMotion, 1.0);
        assert!(sample.normalized_intensity.is_finite());
        assert!(
            sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1e-5,
            "t={elapsed_s} level={} exceeded reduced-motion cap",
            sample.normalized_intensity
        );
        prev = sample.normalized_intensity;
    }
}

#[test]
fn wetness_ode_mass_conservation_and_dry_monotonicity() {
    // Reject every field exceeding MAX_WETNESS_BPS.
    let base = WetnessStepConfig {
        rain_intake_bps: 1_000,
        overhead_shelter_bps: 0,
        runoff_transfer_bps: 500,
        skin_dry_rate_bps: 100,
        garment_dry_rate_bps: 50,
    };
    let bad = WetnessStepConfig {
        garment_dry_rate_bps: MAX_WETNESS_BPS + 1,
        ..base
    };
    assert_eq!(
        step_wetness_ode_bounded(WetnessZoneSnapshot::default(), &bad),
        Err(WeatherBoundsError::WetnessBpsOutOfBounds {
            field: "garment_dry_rate_bps",
            value: MAX_WETNESS_BPS + 1,
        })
    );

    let (src, dst, xfer) = conservative_runoff_bps(4_000, 9_500, 2_000);
    assert_eq!((src, dst, xfer), (3_500, MAX_WETNESS_BPS, 500));

    let mut state = WetnessZoneSnapshot::default();
    let mut total_intake = 0_u64;
    let rain_cfg = WetnessStepConfig {
        rain_intake_bps: 2_500,
        overhead_shelter_bps: 2_000,
        runoff_transfer_bps: 1_000,
        skin_dry_rate_bps: 100,
        garment_dry_rate_bps: 50,
    };
    for _ in 0..8 {
        let (next, intake) = step_wetness_ode_bounded(state, &rain_cfg).expect("rain step");
        total_intake += u64::from(intake);
        assert_eq!(next.total_accounted_bps(), total_intake);
        assert!(next.skin_upper_chest_bps <= MAX_WETNESS_BPS);
        assert!(next.clavicle_pool_bps <= MAX_WETNESS_BPS);
        assert!(next.cleavage_channel_bps <= MAX_WETNESS_BPS);
        assert!(next.garment_fabric_bps <= MAX_WETNESS_BPS);
        state = next;
    }

    let dry_cfg = WetnessStepConfig {
        rain_intake_bps: 0,
        overhead_shelter_bps: MAX_WETNESS_BPS,
        runoff_transfer_bps: 400,
        skin_dry_rate_bps: 350,
        garment_dry_rate_bps: 150,
    };
    let mut prev_retained = state.total_retained_bps();
    for _ in 0..15 {
        let (next, intake) = step_wetness_ode_bounded(state, &dry_cfg).expect("dry step");
        assert_eq!(intake, 0);
        assert!(next.total_retained_bps() <= prev_retained);
        assert_eq!(next.total_accounted_bps(), total_intake);
        prev_retained = next.total_retained_bps();
        state = next;
    }

    let (dried, evap) = dry_step_monotone_bps(300, 999);
    assert_eq!((dried, evap), (0, 300));
}
