#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{
    BodyCapsule, HosieryPreset, SimulationArenaBudget, evaluate_fishnet_coverage,
    evaluate_hosiery_transmittance,
};

#[test]
fn cloth_hair_capsules_and_hosiery_optics_stay_finite_under_extremes() {
    let cap = BodyCapsule {
        center_a: [0.0, 0.0, 0.0],
        center_b: [0.0, 1.0, 0.0],
        radius: 0.1,
    };
    let proj = cap.project_point([f32::NAN, f32::INFINITY, -f32::INFINITY], f32::NAN);
    assert!(proj.iter().all(|c| c.is_finite()));

    let budget = SimulationArenaBudget::default();
    assert!(budget.max_hair_nodes > 0);

    for preset in HosieryPreset::ALL {
        let params = preset.optical_params();
        let sample = evaluate_hosiery_transmittance(f32::NAN, f32::INFINITY, &params);
        assert!(sample.transmittance.is_finite());
        assert!((0.0..=1.0).contains(&sample.transmittance));
        assert!((0.0..=1.0).contains(&sample.opacity));
        assert!((0.0..=1.0).contains(&sample.anisotropic_sheen));

        let net =
            evaluate_fishnet_coverage([f32::NAN, f32::INFINITY], [0.0, -1.0], f32::NAN, &params);
        assert!((0.0..=1.0).contains(&net.coverage));
        assert!((0.0..=1.0).contains(&net.knot_bulge_normal_offset));
        assert!((0.0..=1.0).contains(&net.ambient_occlusion));
    }
}
