#![forbid(unsafe_code)]

use bevy_wesl_gemstone::cpu_ref::{
    beer_lambert_transmittance, cauchy_ior, clamp_ldr_hue_preserving, effective_absorption_rgb,
    fresnel_exact_dielectric, fresnel_schlick_dielectric, intersect_capped_cylinder,
    sample_gem_environment,
};
use bevy_wesl_gemstone::{
    ConcaveMandrelDescriptor, GemstoneParamError, GemstonePlaneUniforms, MAX_GEMSTONE_BOUNCES,
};

#[test]
fn uniforms_validate_checks_bounces_camera_view_proj_planes_and_mandrels() {
    let base = GemstonePlaneUniforms::default();
    base.validate().expect("default uniforms validate");

    let mut zero_bounces = base;
    zero_bounces.counts_and_bounces[2] = 0;
    assert!(matches!(
        zero_bounces.validate(),
        Err(GemstoneParamError::OutOfRange {
            field: "max_bounces",
            ..
        })
    ));

    let mut too_many_bounces = base;
    too_many_bounces.counts_and_bounces[2] = MAX_GEMSTONE_BOUNCES + 1;
    assert!(matches!(
        too_many_bounces.validate(),
        Err(GemstoneParamError::OutOfRange {
            field: "max_bounces",
            ..
        })
    ));

    let mut nan_vp = base;
    nan_vp.view_proj[0][0] = f32::NAN;
    assert!(matches!(
        nan_vp.validate(),
        Err(GemstoneParamError::NonFinite { field: "view_proj" })
    ));

    let mut inf_cam = base;
    inf_cam.camera_pos_exposure[1] = f32::INFINITY;
    assert!(matches!(
        inf_cam.validate(),
        Err(GemstoneParamError::NonFinite {
            field: "camera_pos"
        })
    ));

    let mut bad_plane = base;
    bad_plane.counts_and_bounces[0] = 1;
    bad_plane.planes[0] = [0.0, 0.0, 0.0, 0.5];
    assert!(matches!(
        bad_plane.validate(),
        Err(GemstoneParamError::ZeroVector {
            field: "planes.normal"
        })
    ));

    let mut bad_mandrel = base;
    bad_mandrel.counts_and_bounces[1] = 1;
    bad_mandrel.mandrel_axes[0] = [0.0, 1.0, 0.0, f32::NAN];
    bad_mandrel.mandrel_origins[0] = [0.0, 0.0, 0.0, 0.5];
    assert!(matches!(
        bad_mandrel.validate(),
        Err(GemstoneParamError::NonFinite {
            field: "mandrel.radius"
        })
    ));
}

#[test]
fn cpu_ref_optical_helpers_stay_finite_on_nan_and_inf_inputs() {
    let ior = cauchy_ior(f32::NAN, f32::INFINITY, f32::NAN);
    assert!(ior.is_finite() && ior >= 1.0);

    for f in [
        fresnel_exact_dielectric(f32::NAN, f32::INFINITY, f32::NAN),
        fresnel_schlick_dielectric(f32::NAN, f32::NAN, f32::INFINITY),
    ] {
        assert!(f.is_finite() && (0.0..=1.0).contains(&f));
    }

    let trans = beer_lambert_transmittance(f32::INFINITY, 0.0, f32::NAN);
    assert!(trans.is_finite() && (0.0..=1.0).contains(&trans));

    let abs = effective_absorption_rgb(
        [f32::MAX, f32::MAX, f32::MAX],
        [0.0, 1.0, 0.0],
        [0.1, 0.2, 0.3],
        [0.4, 0.5, 0.6],
        f32::NAN,
    );
    assert!(abs.iter().all(|v| v.is_finite()));

    let ldr = clamp_ldr_hue_preserving([f32::INFINITY, f32::NAN, 2.0], f32::NAN);
    assert!(ldr.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));

    let bad_mandrel = ConcaveMandrelDescriptor {
        axis: [0.0, 1.0, 0.0],
        radius: f32::INFINITY,
        origin: [0.0, 0.0, 0.0],
        half_length: 0.5,
    };
    assert!(intersect_capped_cylinder([0.0, 0.0, 1.0], [0.0, 0.0, -1.0], &bad_mandrel).is_none());

    let env = sample_gem_environment(
        [f32::MAX, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        f32::INFINITY,
        f32::NAN,
    );
    assert!(env.is_finite() && env >= 0.0);
}
