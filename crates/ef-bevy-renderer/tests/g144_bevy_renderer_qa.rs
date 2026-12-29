//! G144 QA regression suite for `ef-bevy-renderer`:
//! ReSTIR PT Enhanced / decorrelation non-finite guards, neural frontier
//! dispatch bounds and fail-closed state initialization, zero-growth
//! double-buffered extraction, and deterministic swarm batch accounting.

#![forbid(unsafe_code)]

use ef_bevy_renderer::{
    ActiveUpscalerKind, DecorrelationConfig, DoubleBufferedExtractor, ExtractedInstance,
    NEURAL_MAX_WORKGROUPS_PER_AXIS, NEURAL_TTB_DVSM_KV_CACHE_BYTES, NeuralFrontierError,
    NeuralFrontierRenderConfig, NeuralFrontierRenderState, NeuralRenderGraphStatus,
    ReconnectionMode, RendererError, RestirPtEnhancedConfig, SwarmComputeTelemetry,
    batch_process_swarm_instances, build_camera_view_proj, compute_neural_dispatch_budget,
};
use ef_gpu_ecs_swarms::SwarmInstanceGpu;

#[test]
fn restir_jacobian_and_decorrelation_fail_closed_on_non_finite() {
    for mode in ReconnectionMode::ALL {
        assert!(!mode.label().is_empty());
    }

    for upscaler in ActiveUpscalerKind::ALL {
        let cfg = RestirPtEnhancedConfig::for_upscaler(upscaler);
        assert!(cfg.validate().is_ok());
        assert_eq!(
            cfg.decorrelation.enabled,
            matches!(upscaler, ActiveUpscalerKind::DlssSrRr)
        );
        assert_eq!(
            cfg.decorrelation.duplication_map_enabled,
            matches!(upscaler, ActiveUpscalerKind::DlssSrRr)
        );
        assert!(cfg.uses_unified_reservoir());
        assert!(cfg.uses_reciprocal_pairing());
    }

    let cfg = RestirPtEnhancedConfig::default();
    assert_eq!(cfg.clamp_jacobian(f32::NAN), 0.0);
    assert_eq!(cfg.clamp_jacobian(f32::INFINITY), 0.0);
    assert_eq!(cfg.clamp_jacobian(f32::NEG_INFINITY), 0.0);
    assert_eq!(cfg.clamp_jacobian(-0.0), 0.0);
    assert_eq!(cfg.clamp_jacobian(0.0), 0.0);
    assert_eq!(cfg.clamp_jacobian(-2.5), 2.5);
    assert_eq!(cfg.clamp_jacobian(999.0), cfg.max_jacobian_clamp);

    let bad_clamp = RestirPtEnhancedConfig {
        max_jacobian_clamp: f32::NAN,
        ..RestirPtEnhancedConfig::default()
    };
    assert!(matches!(
        bad_clamp.validate(),
        Err(RendererError::InvalidRestirConfig(_))
    ));
    assert_eq!(bad_clamp.clamp_jacobian(1.5), 0.0);

    let bad_decorr = DecorrelationConfig {
        enabled: true,
        decorrelation_factor: f32::INFINITY,
        duplication_map_enabled: true,
    };
    assert!(matches!(
        bad_decorr.validate(),
        Err(RendererError::InvalidRestirConfig(_))
    ));

    let neg_footprint = RestirPtEnhancedConfig {
        min_connection_footprint: -0.01,
        ..RestirPtEnhancedConfig::default()
    };
    assert!(matches!(
        neg_footprint.validate(),
        Err(RendererError::InvalidRestirConfig(_))
    ));
}

#[test]
fn neural_frontier_dispatch_bounds_and_invalid_state_fallback() {
    let min_cfg = NeuralFrontierRenderConfig {
        width: 0,
        height: 0,
        ..NeuralFrontierRenderConfig::default()
    };
    let min_budget = compute_neural_dispatch_budget(&min_cfg).expect("0x0 clamps to 1x1");
    assert_eq!(min_budget.workgroups_x, 1);
    assert_eq!(min_budget.workgroups_y, 1);
    assert_eq!(min_budget.workgroups_z, 1);
    assert_eq!(min_budget.kv_cache_bytes, NEURAL_TTB_DVSM_KV_CACHE_BYTES);
    assert!(min_budget.finite_verified);

    let max_cfg = NeuralFrontierRenderConfig {
        width: u32::MAX,
        height: u32::MAX,
        ..NeuralFrontierRenderConfig::default()
    };
    let max_budget = compute_neural_dispatch_budget(&max_cfg).expect("max dims clamp cleanly");
    assert_eq!(max_budget.workgroups_x, NEURAL_MAX_WORKGROUPS_PER_AXIS);
    assert_eq!(max_budget.workgroups_y, NEURAL_MAX_WORKGROUPS_PER_AXIS);
    assert_eq!(max_budget.workgroups_z, 1);

    let bad_kv = NeuralFrontierRenderConfig {
        ttb_dvsm_kv_cache_bytes: 16,
        ..NeuralFrontierRenderConfig::default()
    };
    assert!(matches!(
        compute_neural_dispatch_budget(&bad_kv),
        Err(NeuralFrontierError::NonZeroKvCache { observed_bytes: 16 })
    ));

    let bad_tile = NeuralFrontierRenderConfig {
        mlp_tile_width: 12,
        ..NeuralFrontierRenderConfig::default()
    };
    assert!(matches!(
        compute_neural_dispatch_budget(&bad_tile),
        Err(NeuralFrontierError::InvalidMlpTileWidth { width: 12 })
    ));

    let bad_dim = NeuralFrontierRenderConfig {
        ttb_dvsm_fast_weight_dim: 512,
        ..NeuralFrontierRenderConfig::default()
    };
    assert!(matches!(
        compute_neural_dispatch_budget(&bad_dim),
        Err(NeuralFrontierError::InvalidFastWeightDim { dim: 512 })
    ));

    for bad_aniso in [f32::NAN, f32::INFINITY, -0.01, 1.01] {
        let cfg = NeuralFrontierRenderConfig {
            hosiery_anisotropy_strength: bad_aniso,
            ..NeuralFrontierRenderConfig::default()
        };
        assert!(matches!(
            compute_neural_dispatch_budget(&cfg),
            Err(NeuralFrontierError::InvalidAnisotropyStrength)
        ));
        let state = NeuralFrontierRenderState::from_config(&cfg, true);
        assert_eq!(state.status, NeuralRenderGraphStatus::DeferredPbrFallback);
        assert!(!state.last_descriptor.budget.finite_verified);
        assert!(state.last_error.is_some());
        assert!(
            state
                .last_descriptor
                .hosiery_anisotropy_strength
                .is_finite()
                && (0.0..=1.0).contains(&state.last_descriptor.hosiery_anisotropy_strength)
        );
    }
}

#[test]
fn double_buffer_camera_sanitization_and_swarm_batch_determinism() {
    let mut extractor = DoubleBufferedExtractor::new(8);
    let init_caps = extractor.slot_capacities();
    for frame in 0..12_u64 {
        let slot = extractor.begin_extract_frame(frame);
        for i in 0..8 {
            slot.instances
                .push(ExtractedInstance::identity(frame * 8 + i, 0, 1));
        }
        extractor.commit_and_swap();
        assert_eq!(extractor.read_slot().frame_index, frame);
        assert_eq!(extractor.read_slot().instances.len(), 8);
    }
    assert_eq!(extractor.swap_count(), 12);
    assert_eq!(extractor.slot_capacities(), init_caps);
    assert!(extractor.has_zero_capacity_growth());

    for (eye, target, aspect) in [
        ([f32::NAN, 1.0, 2.0], [0.0, 0.0, 0.0], 16.0 / 9.0),
        ([0.0, 2.0, 4.0], [f32::INFINITY, 0.0, 0.0], 1.5),
        ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], f32::NAN),
        ([0.0, 2.0, 4.0], [0.0, 0.0, 0.0], -2.0),
    ] {
        let mat = build_camera_view_proj(eye, target, aspect);
        assert!(mat.iter().all(|v| v.is_finite()));
    }

    let empty = batch_process_swarm_instances(&[], 16);
    assert_eq!(empty.total_instances, 0);
    assert_eq!(empty.batch_count, 0);
    assert_eq!(empty.compute_workgroups_x, 0);

    let mut telemetry = SwarmComputeTelemetry::default();
    telemetry.record_batch_result(&empty, 0, 6);
    assert_eq!(telemetry.skipped_zero_work_batches, 1);

    let mut instances = Vec::with_capacity(6);
    for i in 0..6_u32 {
        instances.push(SwarmInstanceGpu {
            pos_life: [i as f32, 0.5, -(i as f32), 1.0],
            vel_scale: [0.0, 0.0, 0.0, 1.0],
            entity_id: i,
            alive_flag: u32::from(i % 2 == 0),
            payload: i,
            archetype_id: 0,
        });
    }
    instances[3].pos_life[0] = f32::NAN;

    let r1 = batch_process_swarm_instances(&instances, 2);
    let r2 = batch_process_swarm_instances(&instances, 2);
    assert_eq!(r1.combined_digest, r2.combined_digest);
    assert_eq!(r1.total_instances, 6);
    assert_eq!(r1.alive_instances, 3);
    assert_eq!(r1.non_finite_instances, 1);
    assert_eq!(r1.batch_count, 3);

    telemetry.record_batch_result(&r1, 1, 6);
    assert_eq!(telemetry.nan_or_inf_rejected, 1);
    assert_eq!(telemetry.conservations_verified, 1);
    assert_eq!(telemetry.total_instances_packed, 6);
}
