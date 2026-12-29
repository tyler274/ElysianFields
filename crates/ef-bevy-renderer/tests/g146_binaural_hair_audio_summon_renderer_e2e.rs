#![forbid(unsafe_code)]

use ef_bevy_renderer::{
    DoubleBufferedExtractor, ExtractedInstance, NeuralFrontierRenderConfig, RestirPtEnhancedConfig,
    batch_process_swarm_instances, build_camera_view_proj, compute_neural_dispatch_budget,
    percentile_sorted,
};
use ef_gpu_ecs_swarms::SwarmInstanceGpu;

#[test]
fn camera_view_proj_stays_finite_on_overflowing_finite_coordinates() {
    let cases = [
        ([f32::MAX, f32::MAX, f32::MAX], [0.0, 0.0, 0.0], 16.0 / 9.0),
        ([f32::MAX, f32::MAX, f32::MAX], [0.0, 0.0, 0.0], 0.1),
        ([1.0e25, -1.0e25, 1.0e25], [0.0, 0.0, 0.0], 1.0e-30),
        ([1.0e38, 1.0e38, 0.0], [0.0, 0.0, 0.0], 16.0 / 9.0),
        ([f32::NAN, 1.0, 2.0], [0.0, f32::INFINITY, 0.0], f32::NAN),
        ([0.0, 2.0, 4.0], [0.0, 2.0, 4.0], -4.0),
    ];

    for (eye, look_at, aspect) in cases {
        let mat = build_camera_view_proj(eye, look_at, aspect);
        assert!(
            mat.iter().all(|v| v.is_finite()),
            "expected finite matrix for eye={eye:?} look_at={look_at:?} aspect={aspect}"
        );
    }
}

#[test]
fn restir_percentile_neural_dispatch_and_extractor_stay_bounded_and_deterministic() {
    let restir = RestirPtEnhancedConfig::default();
    for raw in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1.0e25,
        f32::MAX,
        -1.0,
    ] {
        let j = restir.clamp_jacobian(raw);
        assert!(j.is_finite() && j >= 0.0);
    }

    assert_eq!(percentile_sorted(&[], 0.95), 0.0);
    assert_eq!(percentile_sorted(&[1.0, 2.0, 3.0], f32::NAN), 1.0);
    assert_eq!(percentile_sorted(&[1.0, 2.0, 3.0], f32::MAX), 3.0);

    let cfg = NeuralFrontierRenderConfig {
        width: u32::MAX,
        height: u32::MAX,
        ..NeuralFrontierRenderConfig::default()
    };
    let budget = compute_neural_dispatch_budget(&cfg).expect("clamped neural dispatch succeeds");
    assert!(budget.finite_verified);

    let mut extractor = DoubleBufferedExtractor::new(4);
    let init_caps = extractor.slot_capacities();
    let slot = extractor.begin_extract_frame(1);
    slot.instances.push(ExtractedInstance::identity(1, 0, 0));
    extractor.commit_and_swap();
    assert_eq!(extractor.slot_capacities(), init_caps);
    assert!(extractor.has_zero_capacity_growth());

    let instances = [
        SwarmInstanceGpu {
            pos_life: [1.0e25, 0.0, 0.0, 1.0],
            vel_scale: [0.0, 0.0, 0.0, 1.0],
            entity_id: 1,
            alive_flag: 1,
            payload: 0,
            archetype_id: 0,
        },
        SwarmInstanceGpu {
            pos_life: [f32::NAN, 0.0, 0.0, 1.0],
            vel_scale: [0.0, 0.0, 0.0, 1.0],
            entity_id: 2,
            alive_flag: 1,
            payload: 0,
            archetype_id: 0,
        },
    ];
    let r1 = batch_process_swarm_instances(&instances, 2);
    let r2 = batch_process_swarm_instances(&instances, 2);
    assert_eq!(r1.combined_digest, r2.combined_digest);
    assert_eq!(r1.non_finite_instances, 1);
}
