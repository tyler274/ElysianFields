//! Deterministic E2E tests for commander 3D card frame optics uniforms.

#![forbid(unsafe_code)]

use ef_bevy_table_3d::{
    CommanderFrameOpticsInput, CommanderFrameOpticsUniforms, FRAME_MAX_IOR, FRAME_MAX_ROUGHNESS,
    FRAME_MIN_IOR, FRAME_MIN_ROUGHNESS, TABLETOP_REDUCED_MOTION_FLASH_CAP,
    compute_commander_frame_optics, step_storm_flash_peak,
};

#[test]
fn rain_wetness_sheen_and_roughness_are_monotonic_and_clamped() {
    let mut prev_sheen = -1.0_f32;
    let mut prev_clearcoat = -1.0_f32;
    let mut prev_roughness = FRAME_MAX_ROUGHNESS + 1.0;

    for step in 0..=10 {
        let wetness = step as f32 / 10.0;
        let out = compute_commander_frame_optics(
            &CommanderFrameOpticsInput {
                rain_wetness: wetness,
                storm_flash_impulse: 0.0,
                ..CommanderFrameOpticsInput::default()
            },
            0.0,
            0.016,
        );
        assert!(out.all_finite_and_bounded());
        assert!(out.wetness_sheen >= prev_sheen);
        assert!(out.frame_clearcoat >= prev_clearcoat);
        assert!(out.frame_roughness <= prev_roughness);
        prev_sheen = out.wetness_sheen;
        prev_clearcoat = out.frame_clearcoat;
        prev_roughness = out.frame_roughness;
    }

    assert!((prev_roughness - FRAME_MIN_ROUGHNESS).abs() < 1.0e-5);
}

#[test]
fn storm_flash_peak_decays_monotonically_and_clamps_under_reduced_motion() {
    let mut peak = step_storm_flash_peak(0.0, 1.0, 0.016, false);
    assert!((peak - 1.0).abs() < 1.0e-6);

    for _ in 0..12 {
        let next = step_storm_flash_peak(peak, 0.0, 0.05, false);
        assert!(next.is_finite());
        assert!(next >= 0.0);
        assert!(next < peak);
        peak = next;
    }
    assert!(peak < 0.05, "expected flash decay near zero, got {peak}");

    let reduced = step_storm_flash_peak(1.0, 1.0, 0.016, true);
    assert!((reduced - TABLETOP_REDUCED_MOTION_FLASH_CAP).abs() < 1.0e-6);
    let reduced_zero = step_storm_flash_peak(1.0, 0.0, 0.016, true);
    assert_eq!(reduced_zero, 0.0);
}

#[test]
fn refraction_rim_tint_fresnel_monotonic_and_nan_inf_safe() {
    let mut prev_f0 = -1.0_f32;
    let mut prev_strength = -1.0_f32;
    for step in 0..=6 {
        let ior = FRAME_MIN_IOR + (FRAME_MAX_IOR - FRAME_MIN_IOR) * (step as f32 / 6.0);
        let out = compute_commander_frame_optics(
            &CommanderFrameOpticsInput {
                gem_ior: ior,
                gem_dispersion: 0.02 + 0.03 * (step as f32),
                gem_brilliance: 0.7,
                ldr_safe: false,
                reduced_motion: false,
                ..CommanderFrameOpticsInput::default()
            },
            0.0,
            0.016,
        );
        assert!(out.all_finite_and_bounded());
        assert!(out.fresnel_f0 > prev_f0);
        assert!(out.refraction_rim_strength > prev_strength);
        prev_f0 = out.fresnel_f0;
        prev_strength = out.refraction_rim_strength;
    }

    // Adversarial NaN / Inf / negative / extreme inputs clamp cleanly.
    let adv = compute_commander_frame_optics(
        &CommanderFrameOpticsInput {
            rain_wetness: f32::NAN,
            storm_flash_impulse: f32::INFINITY,
            gem_ior: f32::NEG_INFINITY,
            gem_dispersion: f32::NAN,
            gem_brilliance: 999.0,
            base_rim_rgb: [f32::NAN, 99.0, -5.0],
            ldr_safe: true,
            reduced_motion: true,
        },
        f32::NAN,
        f32::INFINITY,
    );
    assert!(adv.all_finite_and_bounded());
    assert!(adv.refraction_rim_tint.iter().all(|c| *c <= 1.0 + 1.0e-6));

    // Deterministic digest and JSON roundtrip.
    let repeat = compute_commander_frame_optics(&CommanderFrameOpticsInput::default(), 0.5, 0.033);
    let again = compute_commander_frame_optics(&CommanderFrameOpticsInput::default(), 0.5, 0.033);
    assert_eq!(repeat, again);
    assert_eq!(repeat.digest_u64, again.digest_u64);
    let json = serde_json::to_string(&repeat).expect("serialize");
    let decoded: CommanderFrameOpticsUniforms = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, repeat);
}
