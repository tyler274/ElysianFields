#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-vfx-summon`:
//! pure-integer particle budget/LOD capping at `u32::MAX`, exact accounting
//! conservation, and weather/gem-foil VFX descriptor sanitization on extreme
//! `1e25`/`NaN`/`Inf`/negative inputs and reduced-motion enforcement.

use ef_vfx_summon::{
    MAX_LOD_DISTANCE_MM, MAX_REDUCED_MOTION_FLASH, MAX_REDUCED_MOTION_RAIN_DENSITY,
    MAX_SINGLE_BURST_PARTICLES, MAX_THUNDER_DELAY_MS, ParticleBudgetPool, SummonPhase,
    VfxQualityTier, WeatherGemVfxInput, build_weather_gem_vfx_descriptor, clamp_burst_request_pure,
    classify_lod_band_pure, lightning_flash_at_delay_ms,
};

#[test]
fn particle_budget_pool_and_lod_culling_conserve_at_u32_max() {
    assert!(classify_lod_band_pure(u32::MAX).is_culled());
    assert!(classify_lod_band_pure(MAX_LOD_DISTANCE_MM).is_culled());
    assert!(clamp_burst_request_pure(u32::MAX, u32::MAX, 0) <= MAX_SINGLE_BURST_PARTICLES);
    assert_eq!(clamp_burst_request_pure(u32::MAX, u32::MAX, u32::MAX), 0);

    let mut pool = ParticleBudgetPool::new(VfxQualityTier::High);
    assert!(
        pool.request_burst(0, 1_000, SummonPhase::HologramRise)
            .is_err()
    );
    let outcome = pool
        .request_burst(u32::MAX, 1_000, SummonPhase::HologramRise)
        .expect("clamped burst");
    assert_eq!(outcome.granted + outcome.dropped, u32::MAX);
    assert!(pool.active() <= pool.cap());
    assert!(pool.is_conserved());

    let trimmed = pool.set_tier(VfxQualityTier::Low);
    assert!(pool.active() <= pool.cap());
    assert!(pool.is_conserved());
    let _ = pool.retire(u32::MAX);
    assert_eq!(pool.active(), 0);
    assert!(pool.is_conserved());
    assert!(trimmed <= VfxQualityTier::High.particle_cap());
}

#[test]
fn weather_gem_vfx_descriptor_sanitizes_extreme_and_reduced_motion_inputs() {
    let extreme = WeatherGemVfxInput {
        rain_intensity: 1.0e25,
        storm_wetness: f32::NAN,
        thunder_delay_ms: f32::INFINITY,
        lightning_flash: f32::MAX,
        gem_optical_score_bps: u16::MAX,
        gem_quality_rank: u8::MAX,
        is_reverse_intaglio: true,
        reduced_motion: true,
    };
    let desc = build_weather_gem_vfx_descriptor(&extreme);
    assert!(desc.rain_streak_density <= MAX_REDUCED_MOTION_RAIN_DENSITY);
    assert_eq!(desc.rivulet_scroll_speed, 0.0);
    assert_eq!(desc.thunder_delay_ms, MAX_THUNDER_DELAY_MS);
    assert!(
        desc.thunder_attenuation.is_finite() && (0.0..=1.0).contains(&desc.thunder_attenuation)
    );
    assert!(desc.flash_intensity <= MAX_REDUCED_MOTION_FLASH);
    assert!(desc.gem_foil_shimmer.is_finite() && (0.0..=1.0).contains(&desc.gem_foil_shimmer));
    assert!(
        desc.intaglio_parallax_depth.is_finite()
            && (0.0..=1.0).contains(&desc.intaglio_parallax_depth)
    );
    assert!(desc.particle_scale_factor.is_finite());

    let neg = lightning_flash_at_delay_ms(-5.0, -100.0, false);
    assert_eq!(neg, 0.0);
}
