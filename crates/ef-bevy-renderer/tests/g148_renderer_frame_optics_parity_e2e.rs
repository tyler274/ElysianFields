//! Deterministic uniform-parity E2E tests between `ef-bevy-renderer` and `ef-bevy-table-3d`.

#![forbid(unsafe_code)]

use ef_bevy_renderer::{
    CommanderFrameOpticsInput, VisualFidelityFrameUniforms, VisualFidelityInput,
    compute_commander_frame_optics, project_commander_frame_optics,
};

#[test]
fn renderer_uniforms_match_table3d_frame_optics_bit_for_bit() {
    let input = VisualFidelityInput {
        rain_intensity: 0.85,
        lightning_flash: 0.90,
        gem_ior: 2.417,
        gem_dispersion: 0.044,
        gem_brilliance: 0.92,
        ldr_safe: false,
        reduced_motion: false,
        ..VisualFidelityInput::default()
    };
    let uniforms = VisualFidelityFrameUniforms::from_input(&input, 0.25, 0.016, 4);
    assert!(uniforms.all_finite_and_bounded());

    let rim = [0.95, 0.78, 0.32];
    let via_renderer = project_commander_frame_optics(&uniforms, rim, 0.6, 0.033);
    let via_table3d = compute_commander_frame_optics(
        &CommanderFrameOpticsInput {
            rain_wetness: uniforms.weather.surface_wetness,
            storm_flash_impulse: uniforms.weather.effective_flash,
            gem_ior: uniforms.gem.ior,
            gem_dispersion: uniforms.gem.dispersion,
            gem_brilliance: uniforms.gem.brilliance,
            base_rim_rgb: rim,
            ldr_safe: uniforms.ldr_safe,
            reduced_motion: uniforms.reduced_motion,
        },
        0.6,
        0.033,
    );

    assert_eq!(via_renderer, via_table3d);
    assert_eq!(via_renderer.digest_u64, via_table3d.digest_u64);
    assert!(via_renderer.all_finite_and_bounded());
    assert!((uniforms.rain_wetness_sheen() - via_table3d.wetness_sheen).abs() < 1.0e-6);

    let decayed = uniforms.storm_flash_attenuated(1.0, 0.1);
    let decayed_zero_impulse = VisualFidelityFrameUniforms::from_input(
        &VisualFidelityInput {
            lightning_flash: 0.0,
            ..input
        },
        0.0,
        0.016,
        5,
    )
    .storm_flash_attenuated(1.0, 0.1);
    assert!(decayed_zero_impulse < 1.0 && decayed_zero_impulse > 0.0);
    assert!(decayed >= decayed_zero_impulse);
}

#[test]
fn adversarial_nan_inf_ldr_and_reduced_motion_stay_bounded() {
    let adv_input = VisualFidelityInput {
        rain_intensity: f32::NAN,
        thunder_distance_m: f32::INFINITY,
        lightning_flash: f32::INFINITY,
        gem_ior: f32::NAN,
        gem_dispersion: f32::NEG_INFINITY,
        gem_brilliance: f32::INFINITY,
        emissive_hdr_rgb: [10.0, f32::NAN, 5.0],
        ldr_safe: true,
        reduced_motion: true,
        ..VisualFidelityInput::default()
    };
    let uniforms = VisualFidelityFrameUniforms::from_input(&adv_input, f32::NAN, f32::NAN, 1);
    assert!(uniforms.all_finite_and_bounded());

    let rim = uniforms.refraction_rim_tint([f32::INFINITY, 0.5, f32::NEG_INFINITY]);
    assert!(
        rim.iter()
            .all(|c| c.is_finite() && (0.0..=1.000_001).contains(c))
    );

    let optics = project_commander_frame_optics(&uniforms, [1.0, 0.9, 0.7], 1.0, 0.05);
    assert!(optics.all_finite_and_bounded());
    assert!(optics.storm_flash_peak <= 0.15 + 1.0e-6);
}
