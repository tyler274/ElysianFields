//! G142.14 QA regression suite for `bevy-weather-core`.
//!
//! Covers temperature-adjusted speed-of-sound monotonicity, overflow-safe thunder
//! delay bounds, fail-closed error paths, dynamic rain wetness clamping and runoff
//! conservation, WeatherDirector non-finite dt resilience, and reduced-motion
//! lightning flash envelope caps.

#![forbid(unsafe_code)]

use bevy_weather_core::{
    LightningMotionMode, MAX_SPEED_OF_SOUND_M_S, MAX_TEMP_C, MAX_THUNDER_DISTANCE_M,
    MAX_WETNESS_BPS, MIN_SPEED_OF_SOUND_M_S, MIN_TEMP_C, REDUCED_MOTION_MAX_FLASH_DELTA,
    REDUCED_MOTION_MAX_FLASH_LEVEL, WeatherBoundsError, WeatherDirector, WeatherPreset,
    compute_thunder_delay_ms, compute_thunder_delay_ms_clamped, conservative_flux_transfer,
    conservative_runoff_bps, dry_step_monotone_bps, evaluate_flash_envelope,
    speed_of_sound_from_temp_c,
};

#[test]
fn speed_of_sound_and_thunder_delay_handle_extreme_temps_and_overflow() {
    let mut prev = 0u64;
    for t in [
        MIN_TEMP_C - 200,
        MIN_TEMP_C,
        -20,
        0,
        20,
        40,
        MAX_TEMP_C,
        MAX_TEMP_C + 200,
    ] {
        let s = speed_of_sound_from_temp_c(t);
        assert!((MIN_SPEED_OF_SOUND_M_S..=MAX_SPEED_OF_SOUND_M_S).contains(&s));
        assert!(s >= prev);
        prev = s;
    }

    assert_eq!(
        compute_thunder_delay_ms(1_000, MIN_SPEED_OF_SOUND_M_S - 1),
        Err(WeatherBoundsError::InvalidSpeedOfSound {
            speed_m_s: MIN_SPEED_OF_SOUND_M_S - 1
        })
    );
    assert_eq!(
        compute_thunder_delay_ms(1_000, MAX_SPEED_OF_SOUND_M_S + 1),
        Err(WeatherBoundsError::InvalidSpeedOfSound {
            speed_m_s: MAX_SPEED_OF_SOUND_M_S + 1
        })
    );
    assert_eq!(
        compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M + 1, 343),
        Err(WeatherBoundsError::DistanceOutOfBounds {
            distance_m: MAX_THUNDER_DISTANCE_M + 1
        })
    );

    let clamped_max = compute_thunder_delay_ms_clamped(u64::MAX, i32::MAX);
    let horizon_hot = compute_thunder_delay_ms(
        MAX_THUNDER_DISTANCE_M,
        speed_of_sound_from_temp_c(MAX_TEMP_C),
    )
    .expect("horizon hot valid");
    assert_eq!(clamped_max, horizon_hot);

    let clamped_cold = compute_thunder_delay_ms_clamped(u64::MAX, i32::MIN);
    let horizon_cold = compute_thunder_delay_ms(
        MAX_THUNDER_DISTANCE_M,
        speed_of_sound_from_temp_c(MIN_TEMP_C),
    )
    .expect("horizon cold valid");
    assert_eq!(clamped_cold, horizon_cold);
    assert!(clamped_cold > clamped_max);
}

#[test]
fn runoff_flux_and_drying_conserve_moisture_strictly_within_bounds() {
    for (src, dst, req) in [
        (0u32, 0u32, 500u32),
        (5_000, 9_800, 1_000),
        (u32::MAX, 0, u32::MAX),
        (u32::MAX, u32::MAX, u32::MAX),
    ] {
        let clamped_src = src.min(MAX_WETNESS_BPS);
        let clamped_dst = dst.min(MAX_WETNESS_BPS);
        let (ns, nd, moved) = conservative_runoff_bps(src, dst, req);
        assert!(ns <= MAX_WETNESS_BPS && nd <= MAX_WETNESS_BPS);
        assert_eq!(ns + moved, clamped_src);
        assert_eq!(clamped_dst + moved, nd);
    }

    for current in [0u32, 1, 5_000, MAX_WETNESS_BPS, u32::MAX] {
        let (next, evap) = dry_step_monotone_bps(current, 12_000);
        assert!(next <= current.min(MAX_WETNESS_BPS));
        assert_eq!(next + evap, current.min(MAX_WETNESS_BPS));
    }

    let (new_src, new_dst, moved_f) = conservative_flux_transfer(0.6, 0.9, 0.5, 0.2);
    assert!(new_src.is_finite() && new_dst.is_finite() && moved_f.is_finite());
    assert!((0.0..=0.1 + 1.0e-5).contains(&moved_f));
    assert!(((new_src + new_dst) - 1.5).abs() < 1.0e-5);
    let (bs, bd, moved_bad) = conservative_flux_transfer(f32::NAN, f32::INFINITY, -1.0, f32::NAN);
    assert!(bs.is_finite() && bd.is_finite() && moved_bad.is_finite() && moved_bad == 0.0);
}

#[test]
fn weather_director_and_reduced_motion_flash_envelope_stay_finite_and_bounded() {
    let mut dir = WeatherDirector::new(WeatherPreset::Clear);
    dir.set_preset_with_duration(WeatherPreset::Thunderstorm, 1.0);
    for dt in [f32::NAN, f32::INFINITY, -2.0, 0.25, 0.25, 0.25, 0.25] {
        dir.step(dt);
        let cur = dir.current;
        assert!(cur.rain_intensity.is_finite() && (0.0..=1.0).contains(&cur.rain_intensity));
        assert!(cur.wind_vec.iter().all(|v| v.is_finite()));
        assert!(cur.fog_density.is_finite() && cur.fog_density >= 0.0);
    }

    // Reduced-motion flash envelope strictly respects peak level and per-step delta caps.
    let mut prev_level = 0.0_f32;
    for step in 0..40 {
        let age_s = (step as f32) * 0.025;
        let sample =
            evaluate_flash_envelope(age_s, prev_level, LightningMotionMode::ReducedMotion, 1.0);
        assert!(sample.normalized_intensity.is_finite());
        assert!(
            (0.0..=REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-5).contains(&sample.normalized_intensity)
        );
        assert!(
            (sample.normalized_intensity - prev_level).abs()
                <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-4
        );
        prev_level = sample.normalized_intensity;
    }
}
