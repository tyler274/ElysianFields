#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-gpu-compute-kernels`:
//! WebGPU dispatch ceiling clamping, `u64::MAX` / zero-stride buffer checks,
//! tile partition conservation, and extreme `1e25`/`f32::MAX`/`NaN`/`Inf`
//! sanitization across all four CPU parity compute kernels.

use ef_gpu_compute_kernels::{
    AcousticAabbGpu, AcousticBatchUniforms, AcousticRayGpu, AcousticRayResultGpu, AcousticTriGpu,
    ComputeDispatchBoundsError, MAX_BUFFER_BYTES, RainParticleGpu, RainSimUniforms,
    TOKEN_FLAG_BOX_CLIP, TOKEN_FLAG_CONE_CLIP, TOKEN_FLAG_MIN_STACK, TokenCompactUniforms,
    TokenSwarmRecordGpu, WEBGPU_MAX_WORKGROUPS_PER_DIM, WetnessElementGpu, WetnessStepUniforms,
    ceil_div, checked_buffer_bytes_pure, clamp_dispatch_dims_pure, compact_token_swarm_cpu,
    dispatch_groups_checked_for, step_rain_splash_cpu, step_wetness_rivulet_cpu,
    tile_partition_range_pure, trace_acoustic_ray_batch_cpu, validate_buffer_bytes_pure,
    validate_dispatch_dims_pure,
};

#[test]
fn dispatch_buffer_and_tile_bounds_reject_zero_and_u64_max() {
    assert_eq!(ceil_div(128, 0), 0);
    assert_eq!(
        clamp_dispatch_dims_pure(u32::MAX, u32::MAX, u32::MAX),
        [WEBGPU_MAX_WORKGROUPS_PER_DIM; 3]
    );
    assert_eq!(
        validate_dispatch_dims_pure(0, 1, 1),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' })
    );
    assert!(validate_dispatch_dims_pure(WEBGPU_MAX_WORKGROUPS_PER_DIM + 1, 1, 1).is_err());
    assert!(dispatch_groups_checked_for(0).is_err());
    assert!(dispatch_groups_checked_for(u32::MAX).is_err());

    assert_eq!(checked_buffer_bytes_pure(16, 0, MAX_BUFFER_BYTES), None);
    assert_eq!(
        checked_buffer_bytes_pure(u64::MAX, 48, MAX_BUFFER_BYTES),
        None
    );
    assert_eq!(
        validate_buffer_bytes_pure(16, 0),
        Err(ComputeDispatchBoundsError::ZeroStride)
    );
    assert_eq!(
        validate_buffer_bytes_pure(u64::MAX, 48),
        Err(ComputeDispatchBoundsError::BufferSizeOverflow)
    );
    assert!(validate_buffer_bytes_pure(MAX_BUFFER_BYTES, 2).is_err());

    assert_eq!(tile_partition_range_pure(100, 0, 1), (0, 0));
    let (off, len) = tile_partition_range_pure(100, 32, u64::MAX);
    assert!(off <= 100 && len == 0);
}

#[test]
fn all_four_cpu_parity_kernels_sanitize_extreme_non_finite_inputs() {
    // Rain splash simulation.
    let rain_u = RainSimUniforms {
        cam_center_dt: [1.0e25, f32::NAN, -1.0e25, f32::INFINITY],
        box_half_extents_ground: [f32::MAX, 0.0, -5.0, f32::NEG_INFINITY],
        wind_fall: [1.0e25, f32::NAN, -1.0e25, f32::MAX],
        rain_params: [2.0, -1.0, 0.0, 0.0],
        particle_count: 2,
        frame_index: 1,
        seed: 42,
        flags: 0,
    };
    let mut particles = [
        RainParticleGpu {
            pos_age: [1.0e25, f32::NAN, -1.0e25, f32::INFINITY],
            vel_life: [f32::MAX, f32::NEG_INFINITY, 0.0, 0.0],
            splash_pos_strength: [f32::NAN, 1.0e25, -2.0, 5.0],
        },
        RainParticleGpu::default(),
    ];
    let _rc = step_rain_splash_cpu(&rain_u, &mut particles, true);
    for p in &particles {
        assert!(p.pos_age.iter().all(|v| v.is_finite()));
        assert!(p.vel_life.iter().all(|v| v.is_finite()));
        assert!(p.splash_pos_strength.iter().all(|v| v.is_finite()));
    }

    // Acoustic ray batch.
    let ac_u = AcousticBatchUniforms {
        ray_count: 2,
        aabb_count: 1,
        tri_count: 1,
        t_min: f32::NAN,
        air_coeff_low: f32::MAX,
        air_coeff_mid: -1.0,
        air_coeff_high: f32::INFINITY,
        ..AcousticBatchUniforms::default()
    };
    let rays = [
        AcousticRayGpu {
            origin_tmin: [1.0e25, 0.0, 0.0, 0.0],
            target_tmax: [0.0, 0.0, 0.0, f32::MAX],
        },
        AcousticRayGpu {
            origin_tmin: [f32::NAN, 0.0, 0.0, 0.0],
            target_tmax: [1.0, 0.0, 0.0, 10.0],
        },
    ];
    let aabbs = [AcousticAabbGpu {
        min_abs_low: [-1.0, -1.0, -1.0, 2.0],
        max_abs_mid: [1.0, 1.0, 1.0, -0.5],
        band_params: [f32::NAN, 0.1, 1.0, 1.0],
    }];
    let tris = [AcousticTriGpu {
        v0_abs_low: [0.0, 0.0, 0.0, 0.5],
        v1_abs_mid: [1.0, 0.0, 0.0, 0.5],
        v2_abs_high: [0.0, 1.0, 0.0, 0.5],
        tri_params: [0.1, 1.0, 1.0, 1.0],
    }];
    let mut results = [AcousticRayResultGpu::default(); 2];
    trace_acoustic_ray_batch_cpu(&ac_u, &rays, &aabbs, &tris, &mut results);
    for r in &results {
        assert!(
            r.attenuation_avg
                .iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
        );
        assert!(r.hit_dist.is_finite() && r.hit_dist >= 0.0);
    }

    // Wetness rivulet step.
    let wet_u = WetnessStepUniforms {
        step_params: [f32::MAX, 2.0, -1.0, 0.0],
        intake_rates: [f32::MAX, -1.0, f32::NAN, 2.0],
        flow_rates_a: [f32::INFINITY; 4],
        flow_rates_b: [f32::NEG_INFINITY; 4],
        puddle_drain_rate: f32::NAN,
        element_count: 1,
        max_substeps: u32::MAX,
        flags: 0,
    };
    let mut elems = [WetnessElementGpu {
        control_upper: [f32::NAN, f32::MAX, -1.0, 2.0],
        torso_channel: [f32::INFINITY, f32::NEG_INFINITY, 0.5, 5.0],
        lower_meta: [-2.0, f32::NAN, 1.0e25, 0.0],
    }];
    let _wc = step_wetness_rivulet_cpu(&wet_u, &mut elems, false);
    assert!(elems[0].is_finite_and_bounded());

    // Token swarm compaction.
    let tok_u = TokenCompactUniforms {
        camera_pos_max_dist: [0.0, 0.0, 0.0, f32::MAX],
        camera_fwd_min_cos: [0.0, 0.0, 0.0, f32::NAN],
        box_half_extents: [f32::MAX, f32::MAX, f32::MAX, 0.0],
        token_count: 2,
        vertex_count: 6,
        min_stack_count: 0,
        flags: TOKEN_FLAG_CONE_CLIP | TOKEN_FLAG_BOX_CLIP | TOKEN_FLAG_MIN_STACK,
    };
    let tokens = [
        TokenSwarmRecordGpu {
            pos_radius: [1.0e25, 0.0, 0.0, f32::MAX],
            stats_tint: [1.0; 4],
            entity_id: 1,
            bucket_id: 1,
            stack_count: 5,
            alive_flag: 1,
        },
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 0.0, -5.0, 0.5],
            stats_tint: [1.0; 4],
            entity_id: 2,
            bucket_id: 1,
            stack_count: 1,
            alive_flag: 1,
        },
    ];
    let mut visible = [0_u32; 2];
    let compacted = compact_token_swarm_cpu(&tok_u, &tokens, &mut visible);
    assert_eq!(compacted.total_alive, 2);
    assert_eq!(compacted.total_visible, 1);
    assert_eq!(visible[0], 2);
}
