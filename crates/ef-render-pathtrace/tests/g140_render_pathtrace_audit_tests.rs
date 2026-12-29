#![forbid(unsafe_code)]

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_pathtrace::{
    BvhTree, DemodulatedGuideSet, DlssBackend, FrameTimingSample, NeuralRadianceCacheSim,
    NrcVoxelKey, PathSample, Ray, Reservoir, RngState, TargetProfile, UpscalerBackend, Vec3,
    VramArenaUsage, audit_frame_budget, evaluate_hosiery_ray_bounce, update_reservoir,
};

#[test]
fn bvh_traversal_handles_corrupted_deserialized_indices_and_cycles() {
    let bad_json = r#"{
        "nodes": [
            {
                "bounds": { "min": { "x": -1.0, "y": -1.0, "z": -1.0 }, "max": { "x": 1.0, "y": 1.0, "z": 1.0 } },
                "kind": { "Internal": { "left": 0, "right": 999 } }
            },
            {
                "bounds": { "min": { "x": -1.0, "y": -1.0, "z": -1.0 }, "max": { "x": 1.0, "y": 1.0, "z": 1.0 } },
                "kind": { "Leaf": { "start": 100, "count": 50 } }
            }
        ],
        "triangles": []
    }"#;
    let tree: BvhTree = serde_json::from_str(bad_json).expect("deserialize tampered BVH");
    let ray = Ray::new(
        Vec3::new(0.0, 0.0, -5.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.0,
        100.0,
    );
    assert!(tree.intersect_ray(&ray).is_none());
}

#[test]
fn hosiery_and_budget_audit_reject_f32_product_and_sum_overflow() {
    let params = HosieryPreset::FishnetFine.optical_params();
    assert!(evaluate_hosiery_ray_bounce(&params, f32::MAX, 2.0, 0.5, [0.1, 0.2]).is_err());

    let timing = FrameTimingSample {
        total_ms: 1.0,
        bvh_build_ms: f32::MAX,
        pathtrace_ms: f32::MAX,
        upscale_ms: 0.0,
        ui_ms: 0.0,
    };
    let report = audit_frame_budget(
        TargetProfile::Desktop60Hz,
        &timing,
        &VramArenaUsage::default(),
    );
    assert!(!report.passed);
    assert!(!report.frame_within_budget);
    assert!(report.violations.iter().any(|v| v.contains("non-finite")));
}

#[test]
fn restir_nrc_and_upscaler_remain_finite_under_f32_max() {
    let mut rng = RngState::new(7);
    let mut res = Reservoir::new();
    let sample = PathSample {
        radiance: [1.0, 1.0, 1.0],
        target_pdf: f32::MAX,
        source_pdf: 1.0,
        sample_id: 1,
    };
    assert!(update_reservoir(&mut res, sample, &mut rng));
    // Second huge sample would overflow weight_sum to Inf; reservoir stays finite.
    let _ = update_reservoir(&mut res, sample, &mut rng);
    assert!(res.weight_sum.is_finite());
    assert!(res.final_weight.is_finite());

    let mut nrc = NeuralRadianceCacheSim::new(4);
    let key = NrcVoxelKey {
        x: 0,
        y: 0,
        z: 0,
        lod: 0,
    };
    nrc.update(key, [f32::MAX, f32::MAX, f32::MAX])
        .expect("NRC handles extreme finite radiance");
    let val = nrc.peek(key).expect("entry present");
    assert!(val.iter().all(|c| c.is_finite()));
    assert!(val[0] > 0.0);

    let upscaled = DlssBackend.reconstruct_frame(&DemodulatedGuideSet {
        diffuse_luminance: f32::MAX,
        specular_luminance: f32::MAX,
        linear_depth: 1.0,
        motion_vector_len: 0.0,
        hosiery_transmittance: 0.5,
        hosiery_coverage: 0.2,
    });
    assert!(upscaled.combined_luminance.is_finite());
}
