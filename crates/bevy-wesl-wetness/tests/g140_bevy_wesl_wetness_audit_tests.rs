#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

use bevy_wesl_wetness::{
    PuddleOpticalConfig, WeatherFxOpticalConfig, WetnessOpticalConfig, WetnessPreset,
    evaluate_porous_wet_fabric, evaluate_puddle_ripple, evaluate_rivulet_sample,
    evaluate_weather_fx_sample,
};

#[test]
fn rivulet_puddle_and_weather_fx_stay_finite_on_non_finite_coords() {
    let wet_cfg = WetnessOpticalConfig {
        rivulet_speed: f32::INFINITY,
        ..WetnessOpticalConfig::default()
    };
    let riv = evaluate_rivulet_sample(
        [f32::NAN, f32::INFINITY],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        f32::INFINITY,
        f32::NAN,
        &wet_cfg,
    );
    assert!(riv.droplet.is_finite() && (0.0..=1.0).contains(&riv.droplet));
    assert!(riv.wake.is_finite() && (0.0..=1.0).contains(&riv.wake));
    assert!(riv.slope_u.is_finite() && riv.slope_v.is_finite());

    let puddle_cfg = PuddleOpticalConfig {
        puddle_height_threshold: f32::NAN,
        ripple_speed: f32::INFINITY,
        ..PuddleOpticalConfig::default()
    };
    let puddle = evaluate_puddle_ripple(
        [f32::INFINITY, f32::NEG_INFINITY],
        0.2,
        f32::NAN,
        true,
        &puddle_cfg,
    );
    assert!(puddle.puddle_mask.is_finite() && (0.0..=1.0).contains(&puddle.puddle_mask));
    assert!(puddle.ripple_normal.iter().all(|c| c.is_finite()));
    assert!(puddle.cobble_dark_scale.is_finite());

    let fx_cfg = WeatherFxOpticalConfig {
        emissive_intensity: f32::INFINITY,
        tint: [f32::INFINITY, f32::NAN, 1.0],
        ..WeatherFxOpticalConfig::default()
    };
    for is_lightning in [false, true] {
        let px = evaluate_weather_fx_sample(
            [f32::INFINITY, f32::NAN],
            f32::INFINITY,
            f32::NEG_INFINITY,
            is_lightning,
            &fx_cfg,
        );
        assert!(
            px.iter().all(|c| c.is_finite() && *c >= 0.0),
            "non-finite or negative weather FX output (lightning={is_lightning}): {px:?}"
        );
        assert!(px[3] <= 1.0);
    }
}

#[test]
fn porous_wet_fabric_handles_infinite_and_extreme_albedo_without_nan() {
    let cfg = WetnessPreset::CrimsonLaceWet
        .character_config()
        .expect("lace preset");
    for base in [
        [f32::INFINITY, f32::INFINITY, f32::INFINITY],
        [f32::MAX, f32::MAX, f32::MAX],
        [f32::NAN, -1.0, 0.5],
    ] {
        let sample = evaluate_porous_wet_fabric(base, 0.85, 0.5, 0.4, &cfg);
        assert!(
            sample.wet_albedo.iter().all(|c| c.is_finite() && *c >= 0.0),
            "non-finite wet_albedo for {base:?}: {:?}",
            sample.wet_albedo
        );
        assert!(sample.luminance_ratio.is_finite() && sample.luminance_ratio >= 0.0);
        assert!(sample.chroma_ratio.is_finite() && sample.chroma_ratio >= 0.0);
        assert!(sample.damp_sheen.is_finite() && sample.damp_sheen >= 0.0);
        assert!(sample.sheer_boost.is_finite() && sample.sheer_boost >= 0.0);
    }
}

#[test]
fn wesl_wetness_source_files_are_strictly_pure_ascii() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = fs::read_dir(&src_dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs source");
            assert!(
                content.is_ascii(),
                "non-ASCII byte detected in {}",
                path.display()
            );
        }
    }
}
