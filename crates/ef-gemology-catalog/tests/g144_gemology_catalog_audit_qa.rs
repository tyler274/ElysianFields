#![forbid(unsafe_code)]

//! G144 QA verifying `OpticalSummary` non-finite sanitization, non-finite
//! optimization step rejection, and deterministic intaglio projection bounds.

use bevy_gemcut_core::OpticalMetrics;
use ef_gemology_catalog::{
    IntaglioProjectionConfig, OpticalSummary, optimize_cut, project_triangles_to_heightfield,
};

#[test]
fn optical_summary_sanitizes_nan_inf_and_out_of_range_metrics() {
    let raw = OpticalMetrics {
        iso_brightness: f64::NAN,
        cos_brightness: f64::INFINITY,
        fire: f64::NEG_INFINITY,
        scintillation: 2.5,
        windowing: -0.25,
        rays_traced: 64,
    };
    let summary = OpticalSummary::from(raw);
    assert_eq!(summary.iso, 0.0);
    assert_eq!(summary.cos, 0.0);
    assert_eq!(summary.fire, 0.0);
    assert_eq!(summary.scint, 1.0);
    assert_eq!(summary.window, 0.0);
    assert_eq!(summary.rays_traced, 64);
}

#[test]
fn optimize_cut_and_intaglio_projection_reject_non_finite_parameters() {
    for bad_step in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0] {
        assert!(optimize_cut("round_brilliant", "quartz", 2, bad_step, None).is_err());
    }

    let positions = [[-1.0_f32, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.5]];
    let indices = [0_u32, 1, 2];

    let bad_gamma = IntaglioProjectionConfig {
        depth_gamma: f32::NAN,
        ..IntaglioProjectionConfig::default()
    };
    assert!(project_triangles_to_heightfield(&positions, &indices, &bad_gamma).is_err());

    let bad_depth = IntaglioProjectionConfig {
        max_depth_mm: f32::INFINITY,
        ..IntaglioProjectionConfig::default()
    };
    assert!(project_triangles_to_heightfield(&positions, &indices, &bad_depth).is_err());

    let bad_positions = [[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    assert!(
        project_triangles_to_heightfield(
            &bad_positions,
            &indices,
            &IntaglioProjectionConfig::default()
        )
        .is_err()
    );

    let ok_cfg = IntaglioProjectionConfig {
        width: 16,
        height: 16,
        ..IntaglioProjectionConfig::default()
    };
    let r1 = project_triangles_to_heightfield(&positions, &indices, &ok_cfg).expect("valid relief");
    let r2 = project_triangles_to_heightfield(&positions, &indices, &ok_cfg)
        .expect("deterministic relief");
    assert_eq!(r1.heightfield_sha256, r2.heightfield_sha256);
    assert!(r1.heightfield_sha256.is_ascii());
}
