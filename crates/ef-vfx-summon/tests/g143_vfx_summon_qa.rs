#![forbid(unsafe_code)]

use ef_vfx_summon::{
    LOD_FAR_MAX_MM, LOD_MID_MAX_MM, LOD_NEAR_MAX_MM, MAX_REDUCED_MOTION_FLASH,
    MAX_REDUCED_MOTION_RAIN_DENSITY, MAX_SINGLE_BURST_PARTICLES, MAX_THUNDER_DELAY_MS,
    ParticleLodBand, VfxQualityTier, WeatherGemVfxInput, allocate_particles_pure,
    build_weather_gem_vfx_descriptor, clamp_burst_request_pure, classify_lod_band_pure,
    lightning_flash_at_delay_ms, retire_particles_pure,
};

#[test]
fn weather_gem_vfx_sanitizes_non_finite_and_enforces_reduced_motion_caps() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 99.0] {
        for reduced_motion in [false, true] {
            let desc = build_weather_gem_vfx_descriptor(&WeatherGemVfxInput {
                rain_intensity: bad,
                storm_wetness: bad,
                thunder_delay_ms: bad,
                lightning_flash: bad,
                gem_optical_score_bps: u16::MAX,
                gem_quality_rank: u8::MAX,
                is_reverse_intaglio: true,
                reduced_motion,
            });
            assert!(desc.rain_streak_density.is_finite());
            assert!(desc.wet_sheen_boost.is_finite());
            assert!(desc.rivulet_scroll_speed.is_finite());
            assert!(desc.thunder_delay_ms.is_finite());
            assert!(desc.thunder_attenuation.is_finite());
            assert!(desc.flash_intensity.is_finite());
            assert!(desc.gem_foil_shimmer.is_finite());
            assert!(desc.intaglio_parallax_depth.is_finite());
            assert!(desc.particle_scale_factor.is_finite());
            assert!(desc.thunder_delay_ms <= MAX_THUNDER_DELAY_MS);
            if reduced_motion {
                assert!(desc.flash_intensity <= MAX_REDUCED_MOTION_FLASH);
                assert!(desc.rain_streak_density <= MAX_REDUCED_MOTION_RAIN_DENSITY);
                assert_eq!(desc.rivulet_scroll_speed, 0.0);
                assert!(desc.gem_foil_shimmer <= 0.5);
                assert!(desc.intaglio_parallax_depth <= 0.35);
                assert_eq!(desc.particle_scale_factor, 0.25);
            }
        }
    }

    let near = lightning_flash_at_delay_ms(1.0, 0.0, false);
    let mid = lightning_flash_at_delay_ms(1.0, 6_000.0, false);
    let far = lightning_flash_at_delay_ms(1.0, MAX_THUNDER_DELAY_MS, false);
    assert!(near >= mid && mid >= far && far >= 0.0);
}

#[test]
fn particle_budget_pool_conserves_allocation_retirement_and_lod_bands() {
    assert_eq!(classify_lod_band_pure(0), ParticleLodBand::Near);
    assert_eq!(
        classify_lod_band_pure(LOD_NEAR_MAX_MM),
        ParticleLodBand::Near
    );
    assert_eq!(
        classify_lod_band_pure(LOD_NEAR_MAX_MM + 1),
        ParticleLodBand::Mid
    );
    assert_eq!(classify_lod_band_pure(LOD_MID_MAX_MM), ParticleLodBand::Mid);
    assert_eq!(
        classify_lod_band_pure(LOD_MID_MAX_MM + 1),
        ParticleLodBand::Far
    );
    assert_eq!(classify_lod_band_pure(LOD_FAR_MAX_MM), ParticleLodBand::Far);
    assert_eq!(
        classify_lod_band_pure(LOD_FAR_MAX_MM + 1),
        ParticleLodBand::Culled
    );
    assert!(ParticleLodBand::Culled.is_culled());

    assert_eq!(
        clamp_burst_request_pure(u32::MAX, VfxQualityTier::Ultra.burst_cap(), 0),
        MAX_SINGLE_BURST_PARTICLES
    );
    assert_eq!(
        clamp_burst_request_pure(200, VfxQualityTier::Ultra.burst_cap(), LOD_FAR_MAX_MM + 1),
        0
    );

    let (active, granted, dropped) = allocate_particles_pure(100, 120, 50);
    assert_eq!(active, 120);
    assert_eq!(granted, 20);
    assert_eq!(dropped, 30);
    assert_eq!(granted + dropped, 50);

    let (after_retire, retired) = retire_particles_pure(active, 120, u32::MAX);
    assert_eq!(after_retire, 0);
    assert_eq!(retired, 120);
}
