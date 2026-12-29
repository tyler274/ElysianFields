#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-render-pathtrace`:
//! BVH/ray/AABB extreme `1e25`/`NaN`/`Inf` safety, ReSTIR reservoir and MIS
//! finite bounds, NRC firefly clamping on `f32::MAX`, and hosiery bounce energy conservation.

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_pathtrace::{
    Aabb, BvhTree, NeuralRadianceCacheSim, NrcVoxelKey, PathSample, Ray, Reservoir, RngState,
    Triangle, Vec3, evaluate_hosiery_ray_bounce, merge_reservoirs, pairwise_mis_weight,
    update_reservoir,
};

#[test]
fn bvh_ray_and_vec3_stay_finite_on_extreme_inputs() {
    assert_eq!(Vec3::new(1.0e25, 0.0, 0.0).normalize(), Vec3::ZERO);
    assert_eq!(Vec3::new(f32::NAN, 1.0, 0.0).normalize(), Vec3::ZERO);
    assert_eq!(Vec3::ZERO.normalize(), Vec3::ZERO);

    let tri = Triangle::new(
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        1,
    );
    let bvh = BvhTree::build(vec![tri]);
    assert_eq!(bvh.triangle_count(), 1);

    let nan_ray = Ray::new(
        Vec3::new(f32::NAN, 0.0, -2.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.001,
        10.0,
    );
    assert!(bvh.intersect_ray(&nan_ray).is_none());
    let zero_ray = Ray::new(Vec3::new(0.0, 0.0, -2.0), Vec3::ZERO, 0.001, 10.0);
    assert!(bvh.intersect_ray(&zero_ray).is_none());
    let huge_ray = Ray::new(
        Vec3::new(1.0e25, 0.0, -2.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.001,
        10.0,
    );
    assert!(bvh.intersect_ray(&huge_ray).is_none());
    assert!(!Aabb::EMPTY.intersect(&huge_ray, 10.0));
}

#[test]
fn restir_nrc_and_hosiery_ray_bounce_conserve_finite_bounds() {
    let mut rng = RngState::new(99);
    let mut dst = Reservoir::new();
    let mut src = Reservoir::new();

    update_reservoir(
        &mut dst,
        PathSample {
            radiance: [f32::MAX, f32::NAN, -1.0],
            target_pdf: 0.0,
            source_pdf: 0.0,
            sample_id: 1,
        },
        &mut rng,
    );
    update_reservoir(
        &mut src,
        PathSample {
            radiance: [1.0, 2.0, 3.0],
            target_pdf: 0.5,
            source_pdf: 0.5,
            sample_id: 2,
        },
        &mut rng,
    );
    let _ = merge_reservoirs(&mut dst, &src, f32::INFINITY, &mut rng);
    assert!(dst.final_weight.is_finite() && dst.final_weight >= 0.0);
    assert!(
        dst.estimate_radiance()
            .iter()
            .all(|c| c.is_finite() && *c >= 0.0)
    );

    assert_eq!(pairwise_mis_weight(0.0, 0.0, 0, 0), 0.0);
    assert!(pairwise_mis_weight(f32::MAX, f32::MAX, u64::MAX, u64::MAX).is_finite());

    let mut nrc = NeuralRadianceCacheSim::new(2);
    let key = NrcVoxelKey {
        x: 0,
        y: 0,
        z: 0,
        lod: 0,
    };
    assert!(nrc.update(key, [f32::NAN, 1.0, 1.0]).is_err());
    nrc.update(key, [f32::MAX, f32::MAX, f32::MAX])
        .expect("firefly clamp");
    let val = nrc.peek(key).expect("cached entry");
    assert!(val.iter().all(|c| c.is_finite() && *c >= 0.0));

    let params = HosieryPreset::FishnetFine.optical_params();
    assert!(evaluate_hosiery_ray_bounce(&params, 1.0e25, 1.0e25, 0.7, [0.5, 0.5]).is_err());
    let bounce =
        evaluate_hosiery_ray_bounce(&params, 1.2, 1.1, 0.75, [0.5, 0.5]).expect("valid bounce");
    assert!(bounce.energy_sum.is_finite() && (bounce.energy_sum - 1.0).abs() < 1.0e-4);
}
