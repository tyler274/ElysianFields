#![forbid(unsafe_code)]

use ef_hsr_sets::mechanics::{ElementalType, PathIdentity};
use ef_vfx_summon::{
    LOD_FAR_MAX_MM, MAX_REDUCED_MOTION_FLASH, MAX_REDUCED_MOTION_RAIN_DENSITY,
    MAX_SINGLE_BURST_PARTICLES, MAX_THUNDER_DELAY_MS, ParticleLodBand, SummonSequence,
    VfxQualityTier, WeatherGemVfxInput, build_weather_gem_vfx_descriptor, clamp_burst_request_pure,
    classify_lod_band_pure, lightning_flash_at_delay_ms,
};

#[test]
fn weather_gem_vfx_sanitizes_non_finite_and_enforces_reduced_motion_clamps() {
    let hostile = WeatherGemVfxInput {
        rain_intensity: f32::NAN,
        storm_wetness: f32::NEG_INFINITY,
        thunder_delay_ms: f32::INFINITY,
        lightning_flash: f32::NAN,
        gem_optical_score_bps: u16::MAX,
        gem_quality_rank: u8::MAX,
        is_reverse_intaglio: true,
        reduced_motion: true,
    };
    let desc = build_weather_gem_vfx_descriptor(&hostile);
    assert!(desc.rain_streak_density.is_finite() && desc.rain_streak_density == 0.0);
    assert!(desc.wet_sheen_boost.is_finite() && desc.wet_sheen_boost == 0.0);
    assert!(desc.rivulet_scroll_speed.is_finite() && desc.rivulet_scroll_speed == 0.0);
    assert_eq!(desc.thunder_delay_ms, MAX_THUNDER_DELAY_MS);
    assert!(desc.flash_intensity.is_finite() && desc.flash_intensity == 0.0);

    let peak_reduced = build_weather_gem_vfx_descriptor(&WeatherGemVfxInput {
        rain_intensity: 1.0,
        storm_wetness: 1.0,
        thunder_delay_ms: 0.0,
        lightning_flash: 1.0,
        gem_optical_score_bps: 10_000,
        gem_quality_rank: 4,
        is_reverse_intaglio: true,
        reduced_motion: true,
    });
    assert!(peak_reduced.flash_intensity <= MAX_REDUCED_MOTION_FLASH);
    assert!(peak_reduced.rain_streak_density <= MAX_REDUCED_MOTION_RAIN_DENSITY);
    assert_eq!(peak_reduced.rivulet_scroll_speed, 0.0);
    assert_eq!(peak_reduced.particle_scale_factor, 0.25);

    assert_eq!(lightning_flash_at_delay_ms(f32::NAN, 0.0, true), 0.0);
    assert!(lightning_flash_at_delay_ms(5.0, -10.0, true) <= MAX_REDUCED_MOTION_FLASH);
}

#[test]
fn summon_sequence_sanitizes_non_finite_duration_and_dt() {
    let mut seq = SummonSequence::new(
        "g144_seq",
        "Lightning Bolt",
        PathIdentity::Destruction,
        Some(ElementalType::Lightning),
        f32::NAN,
    );
    seq.advance(f32::INFINITY);
    let pose = seq.current_pose();
    assert!(pose.hologram_progress.is_finite());
    assert!(pose.fov_deg.is_finite());
    assert!(pose.position.iter().all(|v| v.is_finite()));
    assert!(pose.look_at.iter().all(|v| v.is_finite()));
    let sampled_nan = seq.sample_at(f32::NAN);
    assert!(sampled_nan.hologram_progress.is_finite());
}

#[test]
fn particle_lod_and_burst_caps_stay_bounded() {
    assert_eq!(classify_lod_band_pure(0), ParticleLodBand::Near);
    assert_eq!(
        classify_lod_band_pure(LOD_FAR_MAX_MM + 1),
        ParticleLodBand::Culled
    );
    assert!(
        clamp_burst_request_pure(u32::MAX, VfxQualityTier::Ultra.burst_cap(), 0)
            <= MAX_SINGLE_BURST_PARTICLES
    );
    assert!(
        clamp_burst_request_pure(u32::MAX, VfxQualityTier::Low.burst_cap(), 0)
            <= VfxQualityTier::Low.burst_cap()
    );
    assert_eq!(
        clamp_burst_request_pure(100, VfxQualityTier::Ultra.burst_cap(), LOD_FAR_MAX_MM + 1),
        0
    );
}
