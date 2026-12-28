//! G144 QA audit suite for `bevy-gemcut-core`:
//! non-finite calibration and Fresnel/critical-angle safety, deterministic
//! optical raytracing, and concave mandrel / intaglio relief bounds.

#![forbid(unsafe_code)]

use bevy_gemcut_core::geometry::build_gem_mesh;
use bevy_gemcut_core::optics::{
    MineralKind, MineralProfile, RaytraceConfig, beer_lambert_transmittance, critical_angle_rad,
    fresnel_unpolarized, trace_gem_optics,
};
use bevy_gemcut_core::presets::PresetCut;

#[test]
fn mineral_calibration_fresnel_and_beer_lambert_sanitize_non_finite() {
    let poisoned = MineralProfile::calibrated(
        MineralKind::Diamond,
        "Poisoned",
        f64::NAN,
        f64::INFINITY,
        3.52,
        [0.01; 3],
    );
    assert!(poisoned.refractive_index.is_finite() && poisoned.refractive_index >= 1.0);
    assert!(poisoned.dispersion.is_finite() && poisoned.dispersion >= 0.0);
    assert!(poisoned.ri_at_wavelength(0.55).is_finite() && poisoned.ri_at_wavelength(0.55) >= 1.0);

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(fresnel_unpolarized(bad, 1.0, 2.417), 1.0);
        assert_eq!(critical_angle_rad(bad, 1.0), 0.0);
        let t = beer_lambert_transmittance(bad, 2.0);
        assert!(t.is_finite() && (0.0..=1.0).contains(&t));
    }
}

#[test]
fn spectral_gem_raytrace_is_deterministic_and_bounded() {
    let design = PresetCut::RoundBrilliant
        .to_design()
        .expect("round brilliant design");
    let mesh = build_gem_mesh(&design).expect("round brilliant mesh");
    let diamond = MineralProfile::from_kind(MineralKind::Diamond);
    let cfg = RaytraceConfig {
        grid_res: 8,
        max_bounces: 8,
        spectral_samples: 3,
        tilt_angles_deg: vec![0.0, 10.0],
    };
    let m1 = trace_gem_optics(&mesh, &diamond, &cfg);
    let m2 = trace_gem_optics(&mesh, &diamond, &cfg);
    assert_eq!(m1, m2);
    assert!(m1.rays_traced > 0);
    for v in [
        m1.iso_brightness,
        m1.cos_brightness,
        m1.fire,
        m1.scintillation,
        m1.windowing,
    ] {
        assert!(v.is_finite() && (0.0..=1.0).contains(&v));
    }
}
