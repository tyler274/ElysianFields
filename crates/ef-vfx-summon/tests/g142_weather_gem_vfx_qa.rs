//! G142 integration QA tests for `ef-vfx-summon` weather and intaglio gem-foil
//! VFX descriptor bridge helpers.

#![forbid(unsafe_code)]

use ef_vfx_summon::{
    MAX_REDUCED_MOTION_FLASH, MAX_REDUCED_MOTION_RAIN_DENSITY, MAX_RIVULET_SCROLL_SPEED,
    MAX_THUNDER_DELAY_MS, WEATHER_GEM_SCORE_MAX_BPS, WeatherGemVfxInput,
    build_weather_gem_vfx_descriptor, lightning_flash_at_delay_ms,
};

#[test]
fn non_finite_inputs_sanitize_to_bounded_finite_vfx_descriptor() {
    let input = WeatherGemVfxInput {
        rain_intensity: f32::NAN,
        storm_wetness: f32::INFINITY,
        thunder_delay_ms: f32::NAN,
        lightning_flash: f32::NEG_INFINITY,
        gem_optical_score_bps: u16::MAX,
        gem_quality_rank: u8::MAX,
        is_reverse_intaglio: true,
        reduced_motion: false,
    };
    let d1 = build_weather_gem_vfx_descriptor(&input);
    let d2 = build_weather_gem_vfx_descriptor(&input);
    assert_eq!(d1, d2);
    assert_eq!(d1.rain_streak_density, 0.0);
    assert_eq!(d1.wet_sheen_boost, 0.0);
    assert_eq!(d1.rivulet_scroll_speed, 0.0);
    assert_eq!(d1.thunder_delay_ms, MAX_THUNDER_DELAY_MS);
    assert_eq!(d1.flash_intensity, 0.0);
    assert!(d1.thunder_attenuation.is_finite() && (0.0..=1.0).contains(&d1.thunder_attenuation));
    assert!(d1.gem_foil_shimmer.is_finite() && d1.gem_foil_shimmer == 1.0);
    assert!(d1.intaglio_parallax_depth.is_finite() && d1.intaglio_parallax_depth == 1.0);
    assert!(
        d1.particle_scale_factor.is_finite() && (0.25..=1.0).contains(&d1.particle_scale_factor)
    );
}

#[test]
fn reduced_motion_caps_flash_stops_rivulets_and_scales_particles() {
    let storm = WeatherGemVfxInput {
        rain_intensity: 0.95,
        storm_wetness: 0.90,
        thunder_delay_ms: 0.0,
        lightning_flash: 1.0,
        gem_optical_score_bps: WEATHER_GEM_SCORE_MAX_BPS,
        gem_quality_rank: 4,
        is_reverse_intaglio: true,
        reduced_motion: false,
    };
    let normal = build_weather_gem_vfx_descriptor(&storm);
    let calm = build_weather_gem_vfx_descriptor(&WeatherGemVfxInput {
        reduced_motion: true,
        ..storm
    });

    assert_eq!(normal.flash_intensity, 1.0);
    assert!(normal.rivulet_scroll_speed > 0.0);
    assert!(normal.rivulet_scroll_speed <= MAX_RIVULET_SCROLL_SPEED);

    assert!(calm.flash_intensity <= MAX_REDUCED_MOTION_FLASH);
    assert!(calm.rain_streak_density <= MAX_REDUCED_MOTION_RAIN_DENSITY);
    assert_eq!(calm.rivulet_scroll_speed, 0.0);
    assert_eq!(calm.particle_scale_factor, 0.25);
    assert!(calm.intaglio_parallax_depth <= 0.35);
    assert!(calm.gem_foil_shimmer <= 0.5);
}

#[test]
fn thunder_delay_attenuation_and_gem_score_monotonicity() {
    let mut prev_flash = f32::INFINITY;
    for delay in [0.0_f32, 1_500.0, 6_000.0, 20_000.0, 60_000.0] {
        let f = lightning_flash_at_delay_ms(1.0, delay, false);
        assert!(f.is_finite() && (0.0..=1.0).contains(&f));
        assert!(f <= prev_flash);
        prev_flash = f;
    }

    let table_cut = build_weather_gem_vfx_descriptor(&WeatherGemVfxInput {
        gem_optical_score_bps: 4_000,
        gem_quality_rank: 2,
        is_reverse_intaglio: false,
        ..WeatherGemVfxInput::default()
    });
    let reverse_cut = build_weather_gem_vfx_descriptor(&WeatherGemVfxInput {
        gem_optical_score_bps: 4_000,
        gem_quality_rank: 2,
        is_reverse_intaglio: true,
        ..WeatherGemVfxInput::default()
    });
    let high_cut = build_weather_gem_vfx_descriptor(&WeatherGemVfxInput {
        gem_optical_score_bps: 9_000,
        gem_quality_rank: 4,
        is_reverse_intaglio: true,
        ..WeatherGemVfxInput::default()
    });
    assert!(reverse_cut.intaglio_parallax_depth > table_cut.intaglio_parallax_depth);
    assert!(high_cut.gem_foil_shimmer > reverse_cut.gem_foil_shimmer);
}
