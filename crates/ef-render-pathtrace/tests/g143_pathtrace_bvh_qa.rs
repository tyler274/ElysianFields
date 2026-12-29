//! G143 QA tests for `ef-render-pathtrace` BVH empty/NaN ray guards,
//! ReSTIR reservoir finiteness, and NRC firefly/capacity bounds.

#![forbid(unsafe_code)]

use ef_render_pathtrace::{
    Aabb, BvhTree, NeuralRadianceCacheSim, NrcVoxelKey, PathSample, Ray, Reservoir, RngState,
    Triangle, Vec3, merge_reservoirs, pairwise_mis_weight, update_reservoir,
};

#[test]
fn bvh_aabb_and_triangle_reject_empty_boxes_and_non_finite_rays() {
    let bad_ray = Ray::new(
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -1.0),
        0.0,
        100.0,
    );
    let good_ray = Ray::new(
        Vec3::new(0.0, 0.0, 2.0),
        Vec3::new(0.0, 0.0, -1.0),
        0.0,
        100.0,
    );
    let box_valid = Aabb {
        min: Vec3::new(-1.0, -1.0, -1.0),
        max: Vec3::new(1.0, 1.0, 1.0),
    };

    // Regression guards: EMPTY box and non-finite rays must never report a hit.
    assert!(!Aabb::EMPTY.intersect(&good_ray, 100.0));
    assert!(!box_valid.intersect(&bad_ray, 100.0));
    assert!(!box_valid.intersect(&good_ray, f32::NAN));
    assert!(box_valid.intersect(&good_ray, 100.0));

    let tri = Triangle::new(
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        7,
    );
    assert!(tri.intersect(&bad_ray, 100.0).is_none());
    let hit = tri
        .intersect(&good_ray, 100.0)
        .expect("valid ray hits triangle");
    assert!(hit.0.is_finite() && hit.1.is_finite() && hit.2.is_finite());

    let bvh = BvhTree::build(vec![tri]);
    assert!(bvh.intersect_ray(&bad_ray).is_none());
    assert!(bvh.intersect_ray(&good_ray).is_some());
}

#[test]
fn restir_reservoir_and_mis_sanitize_non_finite_samples() {
    let mut rng = RngState::new(0x05EE_D143);
    let mut r = Reservoir::new();
    let bad_sample = PathSample {
        radiance: [f32::NAN, 1.0, 1.0],
        target_pdf: f32::INFINITY,
        source_pdf: 0.0,
        sample_id: 1,
    };
    assert!(!update_reservoir(&mut r, bad_sample, &mut rng));
    assert_eq!(r.estimate_radiance(), [0.0, 0.0, 0.0]);

    let valid = PathSample {
        radiance: [0.5, 1.0, 1.5],
        target_pdf: 2.0,
        source_pdf: 1.0,
        sample_id: 2,
    };
    assert!(update_reservoir(&mut r, valid, &mut rng));
    let mut dst = Reservoir::new();
    assert!(merge_reservoirs(&mut dst, &r, 1.0, &mut rng));
    assert!(
        dst.estimate_radiance()
            .iter()
            .all(|c| c.is_finite() && *c >= 0.0)
    );
    assert!(!merge_reservoirs(&mut dst, &r, f32::NAN, &mut rng));

    let mis_bad = pairwise_mis_weight(f32::NAN, f32::INFINITY, 4, 4);
    assert_eq!(mis_bad, 0.0);
    let mis_half = pairwise_mis_weight(1.0, 1.0, 4, 4);
    assert!((mis_half - 0.5).abs() < 1.0e-5);
}

#[test]
fn nrc_cache_rejects_non_finite_radiance_clamps_fireflies_and_evicts_lru() {
    let mut cache = NeuralRadianceCacheSim::new(2);
    let k0 = NrcVoxelKey {
        x: 0,
        y: 0,
        z: 0,
        lod: 0,
    };
    let k1 = NrcVoxelKey {
        x: 1,
        y: 0,
        z: 0,
        lod: 0,
    };
    let k2 = NrcVoxelKey {
        x: 2,
        y: 0,
        z: 0,
        lod: 0,
    };

    assert!(cache.update(k0, [f32::NAN, 1.0, 1.0]).is_err());
    assert!(cache.update(k0, [-0.1, 1.0, 1.0]).is_err());

    cache
        .update(k0, [10_000.0, 10_000.0, 10_000.0])
        .expect("clamps firefly");
    let rad = cache.peek(k0).expect("stored");
    assert!(rad.iter().all(|c| c.is_finite() && *c <= 32.0 + 1.0e-3));

    cache.update(k1, [1.0, 1.0, 1.0]).expect("fits capacity");
    let _ = cache.query(k0);
    cache.update(k2, [2.0, 2.0, 2.0]).expect("evicts LRU k1");
    assert_eq!(cache.len(), 2);
    assert!(cache.peek(k0).is_some());
    assert!(cache.peek(k1).is_none());
    assert_eq!(cache.eviction_count(), 1);
}
