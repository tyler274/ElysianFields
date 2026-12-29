//! Pure CPU and config contract QA tests for `ef-gpu-compute-kernels`.
//!
//! Verifies workgroup sizing bounds, 48-byte storage record ABI layouts,
//! uniform byte serialization, compaction/swarm accounting, and deterministic
//! CPU fallback contracts without initializing live GPU hardware.

#![forbid(unsafe_code)]

use ef_gpu_compute_kernels::{
    ACOUSTIC_PRIM_AABB, ACOUSTIC_PRIM_NONE, AcousticAabbGpu, AcousticBatchUniforms, AcousticRayGpu,
    AcousticRayResultGpu, AcousticTriGpu, COMPUTE_DISPATCH_BOUNDS_KANI_HARNESS_COUNT,
    ComputeDispatchBoundsError, ComputeKernelId, DEFAULT_ACOUSTIC_RAY_COUNT,
    DEFAULT_RAIN_PARTICLE_COUNT, DEFAULT_TOKEN_SWARM_COUNT, DEFAULT_WETNESS_ELEMENT_COUNT,
    INVALID_PRIM_INDEX, MAX_BUFFER_BYTES, RainParticleGpu, RainSimUniforms, TOKEN_FLAG_BOX_CLIP,
    TOKEN_FLAG_CONE_CLIP, TOKEN_FLAG_MIN_STACK, TokenCompactUniforms, TokenSwarmRecordGpu,
    WEBGPU_MAX_WORKGROUPS_PER_DIM, WORKGROUP_SIZE_X, WetnessElementGpu, WetnessStepUniforms,
    ceil_div, checked_buffer_bytes_pure, clamp_dispatch_dims_pure, compact_token_swarm_cpu,
    dispatch_groups_checked_for, dispatch_groups_for, step_rain_splash_cpu,
    step_wetness_rivulet_cpu, tile_partition_range_pure, trace_acoustic_ray_batch_cpu,
    validate_all_kernels, validate_buffer_bytes_pure, validate_dispatch_dims_pure,
};

#[test]
fn workgroup_dispatch_bounds_and_tile_partition_conservation() {
    const {
        assert!(COMPUTE_DISPATCH_BOUNDS_KANI_HARNESS_COUNT == 2);
        assert!(WORKGROUP_SIZE_X == 64);
    }

    assert_eq!(ceil_div(128, 0), 0);
    assert_eq!(dispatch_groups_for(0), 0);
    assert_eq!(
        dispatch_groups_checked_for(0),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' })
    );
    assert_eq!(
        dispatch_groups_checked_for(DEFAULT_RAIN_PARTICLE_COUNT),
        Ok(DEFAULT_RAIN_PARTICLE_COUNT.div_ceil(WORKGROUP_SIZE_X))
    );

    assert_eq!(
        validate_dispatch_dims_pure(1, 0, 1),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'Y' })
    );
    assert_eq!(
        validate_dispatch_dims_pure(1, 1, 0),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'Z' })
    );
    assert_eq!(
        validate_dispatch_dims_pure(
            WEBGPU_MAX_WORKGROUPS_PER_DIM + 1,
            WEBGPU_MAX_WORKGROUPS_PER_DIM,
            WEBGPU_MAX_WORKGROUPS_PER_DIM
        ),
        Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'X',
            value: WEBGPU_MAX_WORKGROUPS_PER_DIM + 1,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        })
    );
    assert_eq!(
        validate_dispatch_dims_pure(1, 1, WEBGPU_MAX_WORKGROUPS_PER_DIM + 1),
        Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'Z',
            value: WEBGPU_MAX_WORKGROUPS_PER_DIM + 1,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        })
    );
    assert_eq!(
        validate_dispatch_dims_pure(
            WEBGPU_MAX_WORKGROUPS_PER_DIM,
            WEBGPU_MAX_WORKGROUPS_PER_DIM,
            WEBGPU_MAX_WORKGROUPS_PER_DIM
        ),
        Ok([WEBGPU_MAX_WORKGROUPS_PER_DIM; 3])
    );
    assert_eq!(
        clamp_dispatch_dims_pure(u32::MAX, u32::MAX, u32::MAX),
        [WEBGPU_MAX_WORKGROUPS_PER_DIM; 3]
    );

    for (total, tile_size) in [(1_000_u64, 64_u64), (13_u64, 5_u64)] {
        let num_tiles = total.div_ceil(tile_size);
        let mut cursor = 0_u64;
        for idx in 0..num_tiles {
            let (offset, len) = tile_partition_range_pure(total, tile_size, idx);
            assert_eq!(offset, cursor);
            assert!(len >= 1 && len <= tile_size);
            cursor += len;
        }
        assert_eq!(cursor, total);
        assert_eq!(
            tile_partition_range_pure(total, tile_size, num_tiles),
            (total, 0)
        );
    }

    for kernel in ComputeKernelId::ALL {
        let count = kernel.default_element_count();
        assert_eq!(kernel.default_dispatch_groups(), dispatch_groups_for(count));
        let bytes =
            validate_buffer_bytes_pure(u64::from(count), 48).expect("48-byte storage buffer fits");
        assert!(bytes <= MAX_BUFFER_BYTES);
        assert_eq!(
            checked_buffer_bytes_pure(u64::from(count), 48, MAX_BUFFER_BYTES),
            Some(bytes)
        );
    }
}

#[test]
fn pod_abi_48_byte_layouts_and_uniform_serialization_contracts() {
    const {
        assert!(core::mem::size_of::<RainParticleGpu>() == 48);
        assert!(core::mem::size_of::<WetnessElementGpu>() == 48);
        assert!(core::mem::size_of::<TokenSwarmRecordGpu>() == 48);
        assert!(core::mem::size_of::<AcousticAabbGpu>() == 48);
        assert!(core::mem::size_of::<AcousticRayGpu>() == 32);
        assert!(core::mem::size_of::<AcousticRayResultGpu>() == 32);
        assert!(core::mem::size_of::<AcousticTriGpu>() == 64);
        assert!(RainSimUniforms::BYTE_SIZE == 80);
        assert!(AcousticBatchUniforms::BYTE_SIZE == 32);
        assert!(WetnessStepUniforms::BYTE_SIZE == 80);
        assert!(TokenCompactUniforms::BYTE_SIZE == 64);
    }

    let rain_bytes = RainSimUniforms::default().to_le_bytes();
    assert_eq!(
        u32::from_le_bytes([
            rain_bytes[64],
            rain_bytes[65],
            rain_bytes[66],
            rain_bytes[67]
        ]),
        DEFAULT_RAIN_PARTICLE_COUNT
    );

    let ac_bytes = AcousticBatchUniforms::default().to_le_bytes();
    assert_eq!(
        u32::from_le_bytes([ac_bytes[0], ac_bytes[1], ac_bytes[2], ac_bytes[3]]),
        DEFAULT_ACOUSTIC_RAY_COUNT
    );

    let wet_bytes = WetnessStepUniforms::default().to_le_bytes();
    assert_eq!(
        u32::from_le_bytes([wet_bytes[68], wet_bytes[69], wet_bytes[70], wet_bytes[71]]),
        DEFAULT_WETNESS_ELEMENT_COUNT
    );

    let tok_u = TokenCompactUniforms::default();
    let tok_bytes = tok_u.to_le_bytes();
    assert_eq!(
        u32::from_le_bytes([tok_bytes[48], tok_bytes[49], tok_bytes[50], tok_bytes[51]]),
        DEFAULT_TOKEN_SWARM_COUNT
    );
    assert_eq!(
        u32::from_le_bytes([tok_bytes[52], tok_bytes[53], tok_bytes[54], tok_bytes[55]]),
        tok_u.vertex_count
    );

    let suite_a = validate_all_kernels().expect("kernel suite validation A");
    let suite_b = validate_all_kernels().expect("kernel suite validation B");
    assert!(suite_a.all_valid && suite_b.all_valid);
    assert_eq!(suite_a.total_kernels, 4);
    assert_eq!(suite_a.suite_digest, suite_b.suite_digest);
    for entry in &suite_a.entries {
        assert!(entry.validation.validation_ok);
        assert_eq!(
            entry.validation.bindings.len(),
            entry.kernel.expected_binding_count()
        );
        assert_eq!(
            entry.default_dispatch_groups,
            dispatch_groups_for(entry.default_elements)
        );
    }
}

#[test]
fn cpu_fallback_compaction_swarm_and_step_determinism() {
    let tok_u = TokenCompactUniforms {
        camera_pos_max_dist: [0.0, 0.0, 0.0, 20.0],
        camera_fwd_min_cos: [0.0, 0.0, -1.0, 0.5],
        box_half_extents: [10.0, 10.0, 10.0, 0.0],
        token_count: 5,
        vertex_count: 6,
        min_stack_count: 2,
        flags: TOKEN_FLAG_CONE_CLIP | TOKEN_FLAG_BOX_CLIP | TOKEN_FLAG_MIN_STACK,
    };
    let tokens = [
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 0.0, -5.0, 0.5],
            entity_id: 101,
            stack_count: 3,
            alive_flag: 1,
            ..TokenSwarmRecordGpu::default()
        },
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 0.0, -5.0, 0.5],
            entity_id: 102,
            stack_count: 3,
            alive_flag: 0,
            ..TokenSwarmRecordGpu::default()
        },
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 0.0, 5.0, 0.5],
            entity_id: 103,
            stack_count: 3,
            alive_flag: 1,
            ..TokenSwarmRecordGpu::default()
        },
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 15.0, -5.0, 0.5],
            entity_id: 104,
            stack_count: 3,
            alive_flag: 1,
            ..TokenSwarmRecordGpu::default()
        },
        TokenSwarmRecordGpu {
            pos_radius: [0.0, 0.0, -6.0, 0.5],
            entity_id: 105,
            stack_count: 1,
            alive_flag: 1,
            ..TokenSwarmRecordGpu::default()
        },
    ];
    let mut visible_a = [0u32; 5];
    let mut visible_b = [0u32; 5];
    let res_a = compact_token_swarm_cpu(&tok_u, &tokens, &mut visible_a);
    let res_b = compact_token_swarm_cpu(&tok_u, &tokens, &mut visible_b);
    assert_eq!(res_a, res_b);
    assert_eq!(visible_a, visible_b);
    assert_eq!(res_a.total_alive + res_a.culled_dead, tokens.len() as u32);
    assert_eq!(
        res_a.total_visible + res_a.culled_frustum,
        res_a.total_alive
    );
    assert_eq!(res_a.total_visible, 1);
    assert_eq!(res_a.culled_dead, 2);
    assert_eq!(res_a.culled_frustum, 2);
    assert_eq!(res_a.dispatch_args, [6, 1, 0, 0]);
    assert_eq!(&visible_a[..res_a.total_visible as usize], &[101]);

    let rain_u = RainSimUniforms {
        particle_count: 4,
        frame_index: 3,
        ..RainSimUniforms::default()
    };
    let init_rain = [RainParticleGpu {
        pos_age: [0.0, 5.0, 0.0, 0.1],
        vel_life: [1.0, -14.0, -0.5, 1.0],
        splash_pos_strength: [0.0, 0.0, 0.0, 0.0],
    }; 4];
    let mut rain_a = init_rain;
    let mut rain_b = init_rain;
    let rc_a = step_rain_splash_cpu(&rain_u, &mut rain_a, false);
    let rc_b = step_rain_splash_cpu(&rain_u, &mut rain_b, false);
    assert_eq!(rc_a, rc_b);
    assert_eq!(rain_a, rain_b);
    for p in &rain_a {
        assert!(p.pos_age.iter().all(|v| v.is_finite()));
        assert!(p.vel_life.iter().all(|v| v.is_finite()));
        assert!(p.splash_pos_strength.iter().all(|v| v.is_finite()));
    }

    let wet_u = WetnessStepUniforms {
        element_count: 2,
        ..WetnessStepUniforms::default()
    };
    let init_wet = [
        WetnessElementGpu::dry(0.0, 0.5),
        WetnessElementGpu {
            control_upper: [1.0, 0.0, 0.4, 0.5],
            torso_channel: [0.4, 0.2, 0.1, 0.3],
            lower_meta: [0.2, 0.1, 0.3, 1.0],
        },
    ];
    let mut wet_a = init_wet;
    let mut wet_b = init_wet;
    let wc_a = step_wetness_rivulet_cpu(&wet_u, &mut wet_a, false);
    let wc_b = step_wetness_rivulet_cpu(&wet_u, &mut wet_b, false);
    assert_eq!(wc_a, wc_b);
    assert_eq!(wet_a, wet_b);
    assert_eq!(wc_a.processed_count, 2);
    assert_eq!(wc_a.sheltered_drying_count, 1);
    for elem in &wet_a {
        assert!(elem.is_finite_and_bounded());
    }

    let ac_u = AcousticBatchUniforms {
        ray_count: 2,
        aabb_count: 1,
        tri_count: 0,
        ..AcousticBatchUniforms::default()
    };
    let rays = [
        AcousticRayGpu {
            origin_tmin: [0.0, 0.0, 0.0, 0.001],
            target_tmax: [0.0, 5.0, 0.0, 10.0],
        },
        AcousticRayGpu {
            origin_tmin: [0.0, 0.0, 0.0, 0.001],
            target_tmax: [10.0, 0.0, 0.0, 10.0],
        },
    ];
    let aabbs = [AcousticAabbGpu {
        min_abs_low: [4.0, -1.0, -1.0, 0.3],
        max_abs_mid: [6.0, 1.0, 1.0, 0.5],
        band_params: [0.7, 0.05, 1.0, 1.0],
    }];
    let mut out_a = [AcousticRayResultGpu::default(); 2];
    let mut out_b = [AcousticRayResultGpu::default(); 2];
    trace_acoustic_ray_batch_cpu(&ac_u, &rays, &aabbs, &[], &mut out_a);
    trace_acoustic_ray_batch_cpu(&ac_u, &rays, &aabbs, &[], &mut out_b);
    assert_eq!(out_a, out_b);
    assert_eq!(out_a[0].closest_prim_kind, ACOUSTIC_PRIM_NONE);
    assert_eq!(out_a[0].closest_prim_index, INVALID_PRIM_INDEX);
    assert_eq!(out_a[0].hit_count, 0);
    assert_eq!(out_a[1].closest_prim_kind, ACOUSTIC_PRIM_AABB);
    assert_eq!(out_a[1].closest_prim_index, 0);
    assert_eq!(out_a[1].hit_count, 1);
    assert!(
        out_a[1]
            .attenuation_avg
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    );
}
