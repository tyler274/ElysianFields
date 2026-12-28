#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, ClothSolver, HairSolver, HosieryPreset, MAX_SUBSTEPS, SimError,
    SimulationArenaBudget, evaluate_fishnet_coverage, evaluate_hosiery_transmittance,
};

#[test]
fn cloth_and_hair_reject_substeps_above_cap() {
    let budget = SimulationArenaBudget::default();
    let mut cloth = ClothSolver::new(budget);
    cloth.substeps = MAX_SUBSTEPS + 1;
    assert!(matches!(
        cloth.step([0.0, -9.81, 0.0], &[]),
        Err(SimError::InvalidInput(_))
    ));

    let mut hair = HairSolver::new(budget);
    assert!(matches!(
        hair.step([0.0, -9.81, 0.0], &[], MAX_SUBSTEPS + 1),
        Err(SimError::InvalidInput(_))
    ));
}

#[test]
fn capsule_and_hosiery_stay_finite_on_extreme_inputs() {
    let extreme_capsule = BodyCapsule {
        center_a: [-f32::MAX * 0.5, 0.0, 0.0],
        center_b: [f32::MAX * 0.5, 0.0, 0.0],
        radius: 0.1,
    };
    let projected = extreme_capsule.project_point([f32::MAX * 0.5, 0.0, 0.0], 0.01);
    assert!(projected.iter().all(|v| v.is_finite()));

    let params = HosieryPreset::FishnetFine.optical_params();
    let fish = evaluate_fishnet_coverage([f32::MAX, f32::NAN], [0.1, 0.1], f32::NAN, &params);
    assert!(fish.coverage.is_finite() && (0.0..=1.0).contains(&fish.coverage));
    assert!(fish.knot_bulge_normal_offset.is_finite());
    assert!(fish.ambient_occlusion.is_finite());

    let sample = evaluate_hosiery_transmittance(f32::NAN, f32::INFINITY, &params);
    assert!(sample.transmittance.is_finite() && (0.0..=1.0).contains(&sample.transmittance));
    assert!(sample.opacity.is_finite() && (0.0..=1.0).contains(&sample.opacity));
    assert!(sample.anisotropic_sheen.is_finite());
}
