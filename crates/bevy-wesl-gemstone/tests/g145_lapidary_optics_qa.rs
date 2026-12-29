//! G145 E2E QA suite for `bevy-wesl-gemstone` verifying non-finite ambient IOR
//! and radiance sanitization, critical-angle bounds, and all 10 shader permutations.

#![forbid(unsafe_code)]

use bevy_wesl_gemstone::cpu_ref::{
    CpuTraceParams, critical_angle_rad, trace_monochromatic_gem, trace_spectral_gem_rgb,
    trace_spectral_intaglio_rgb,
};
use bevy_wesl_gemstone::{GemstonePermutation, validate_all_gemstone_permutations};

const CUBE_PLANES: [[f32; 4]; 6] = [
    [1.0, 0.0, 0.0, 1.0],
    [-1.0, 0.0, 0.0, 1.0],
    [0.0, 1.0, 0.0, 1.0],
    [0.0, -1.0, 0.0, 1.0],
    [0.0, 0.0, 1.0, 1.0],
    [0.0, 0.0, -1.0, 1.0],
];

#[test]
fn non_finite_ambient_ior_and_sun_intensity_fail_safe_to_finite_rgb() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let ca = critical_angle_rad(bad, 1.0);
        assert!(ca.is_finite() && (0.0..=core::f32::consts::FRAC_PI_2).contains(&ca));
        let ca_lo = critical_angle_rad(2.417, bad);
        assert!(ca_lo.is_finite() && (0.0..=core::f32::consts::FRAC_PI_2).contains(&ca_lo));

        let params = CpuTraceParams {
            entry_pos: [0.0, 1.0, 0.0],
            view_dir: [0.1, -0.95, 0.1],
            entry_normal: [0.0, 1.0, 0.0],
            planes: &CUBE_PLANES,
            mandrels: &[],
            b0: 2.38,
            b1: 0.014,
            ambient_ior: bad,
            absorption_rgb: [0.02, 0.04, 0.08],
            pleochroic_rgb: [0.05, 0.02, 0.01],
            pleochroic_strength: 0.5,
            c_axis: [0.0, 1.0, 0.0],
            path_scale: 1.0,
            sun_dir: [0.3, 0.9, 0.2],
            sun_intensity: f32::MAX,
            roughness: 0.1,
            max_bounces: 6,
            band_count: 6,
            use_schlick: false,
            enable_pleochroism: true,
            ldr_clamp: Some(1.0),
        };
        let mono = trace_monochromatic_gem(&params, 550.0);
        assert!(mono.is_finite() && mono >= 0.0);

        let rgb = trace_spectral_gem_rgb(&params);
        assert!(rgb.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));

        let (irgb, parallax) = trace_spectral_intaglio_rgb(&params, [0.5, 0.5], true, true);
        assert!(
            irgb.iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );
        assert!(parallax.iter().all(|p| p.is_finite()));
    }
}

#[test]
fn all_ten_gemstone_wesl_permutations_validate_cleanly() {
    let suite = validate_all_gemstone_permutations().expect("all 10 WESL permutations validate");
    assert!(suite.all_valid);
    assert_eq!(suite.total_permutations, GemstonePermutation::ALL.len());
    assert_eq!(suite.reports.len(), GemstonePermutation::ALL.len());
}
