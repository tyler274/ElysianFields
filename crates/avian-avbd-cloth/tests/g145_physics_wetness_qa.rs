#![forbid(unsafe_code)]

use avian_avbd_cloth::{
    GarterStrapRig, ThighCapsuleProxy, WetHosieryCouplingParams, compute_garter_tension_n,
    compute_skindentation_depth_m, compute_wet_effective_mass_kg, compute_wet_jiggle_damping,
};
use bevy::math::Vec3;

#[test]
fn garter_strap_sanitizes_non_finite_tension_and_compliance_fields() {
    let mut capsule = ThighCapsuleProxy::new(1, Vec3::new(0.0, 0.8, 0.0), Vec3::ZERO, 0.09);
    capsule.bulge_ratio = f32::INFINITY;
    capsule.skin_compliance = f32::NAN;

    let mut rig =
        GarterStrapRig::circular_loop("audit_loop", &capsule, 0.5, 0.015, 6.0).expect("valid rig");
    rig.clasp_tension = f32::INFINITY;
    rig.reference_tension = f32::INFINITY;
    rig.rest_circumference = f32::NAN;
    rig.elastic_compliance = f32::NAN;

    let samples = rig.evaluate_centerline(&capsule).expect("samples ok");
    assert!(!samples.is_empty());
    for s in &samples {
        assert!(s.local_tension.is_finite());
        assert!((0.0..=1.0).contains(&s.local_tension));
        assert!(s.position.is_finite());
    }

    let pts = vec![capsule.surface_point(0.5, 0.0, 0.0); 3];
    let tris = vec![[0, 1, 2]];
    let buf = rig
        .compute_skindentation_buffer(1, &pts, &pts, &tris, &capsule)
        .expect("buffer ok");
    assert!(buf.peak_pressure.is_finite());
    assert!(buf.max_trough_depth.is_finite());
    assert!(buf.max_bulge_weight.is_finite());
}

#[test]
fn wet_hosiery_coupling_stays_finite_and_bounded_under_extreme_inputs() {
    let p = WetHosieryCouplingParams::default();
    let mass = compute_wet_effective_mass_kg(f32::INFINITY, f32::NAN, f32::INFINITY);
    let damp = compute_wet_jiggle_damping(f32::NAN, 1.0, f32::INFINITY);
    let tension = compute_garter_tension_n(f32::INFINITY, f32::INFINITY, f32::INFINITY, f32::NAN);
    let depth = compute_skindentation_depth_m(
        f32::INFINITY,
        f32::INFINITY,
        tension,
        p.garter_tension_ceiling_n,
        p.max_skindent_depth_m,
    );
    assert!(mass.is_finite() && mass >= 0.001);
    assert!(damp.is_finite() && damp >= 0.05);
    assert!(tension.is_finite() && tension >= 0.0);
    assert!(depth.is_finite() && depth <= p.max_skindent_depth_m);
}
