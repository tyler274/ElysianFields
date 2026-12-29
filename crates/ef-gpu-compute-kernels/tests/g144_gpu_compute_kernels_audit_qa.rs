#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-gpu-compute-kernels` covering non-finite CPU
//! reference sanitization, NaN AABB/endpoint fail-closed checks, and dispatch bounds.

use ef_gpu_compute_kernels::{
    ACOUSTIC_PRIM_NONE, AcousticAabbGpu, AcousticBatchUniforms, AcousticRayGpu,
    AcousticRayResultGpu, ComputeDispatchBoundsError, INVALID_PRIM_INDEX, MAX_BUFFER_BYTES,
    RainParticleGpu, RainSimUniforms, TokenCompactUniforms, TokenSwarmRecordGpu,
    WEBGPU_MAX_WORKGROUPS_PER_DIM, checked_buffer_bytes_pure, compact_token_swarm_cpu,
    step_rain_splash_cpu, trace_acoustic_ray_batch_cpu, validate_buffer_bytes_pure,
    validate_dispatch_dims_pure,
};

#[test]
fn cpu_ref_sanitizes_non_finite_splash_rays_and_clip_extents() {
    let rain_u = RainSimUniforms {
        particle_count: 1,
        ..RainSimUniforms::default()
    };
    let mut particles = [RainParticleGpu {
        pos_age: [0.0, 10.0, 0.0, 0.0],
        vel_life: [0.0, -1.0, 0.0, 10.0],
        splash_pos_strength: [f32::NAN, f32::INFINITY, 0.2, 0.5],
    }];
    let _ = step_rain_splash_cpu(&rain_u, &mut particles, false);
    assert!(
        particles[0]
            .splash_pos_strength
            .iter()
            .all(|v| v.is_finite())
    );

    let ac_u = AcousticBatchUniforms {
        ray_count: 2,
        aabb_count: 1,
        tri_count: 0,
        t_min: f32::NAN,
        air_coeff_low: f32::NAN,
        air_coeff_mid: f32::INFINITY,
        air_coeff_high: -5.0,
        ..AcousticBatchUniforms::default()
    };
    let rays = [
        AcousticRayGpu {
            origin_tmin: [f32::NAN, 0.0, 0.0, 0.0],
            target_tmax: [1.0, 0.0, 0.0, 0.0],
        },
        AcousticRayGpu {
            origin_tmin: [0.0, 0.0, 0.0, 0.0],
            target_tmax: [5.0, 0.0, 0.0, f32::INFINITY],
        },
    ];
    let aabbs = [AcousticAabbGpu {
        min_abs_low: [f32::NAN, -1.0, -1.0, 0.5],
        max_abs_mid: [2.0, 1.0, 1.0, 0.5],
        band_params: [0.5, 0.1, 1.0, 1.0],
    }];
    let mut results = [AcousticRayResultGpu::default(); 2];
    trace_acoustic_ray_batch_cpu(&ac_u, &rays, &aabbs, &[], &mut results);
    for r in &results {
        assert!(r.attenuation_avg.iter().all(|v| v.is_finite()));
        assert!(r.hit_dist.is_finite());
        assert_eq!(r.hit_count, 0);
        assert_eq!(r.closest_prim_index, INVALID_PRIM_INDEX);
        assert_eq!(r.closest_prim_kind, ACOUSTIC_PRIM_NONE);
    }

    let tok_u = TokenCompactUniforms {
        camera_pos_max_dist: [0.0, 0.0, 0.0, f32::INFINITY],
        box_half_extents: [f32::NAN, 10.0, 10.0, 0.0],
        token_count: 1,
        ..TokenCompactUniforms::default()
    };
    let tokens = [TokenSwarmRecordGpu {
        pos_radius: [5.0, 0.0, 0.0, 0.5],
        stats_tint: [1.0, 1.0, 1.0, 0.0],
        entity_id: 7,
        bucket_id: 1,
        stack_count: 1,
        alive_flag: 1,
    }];
    let mut visible = [0_u32; 1];
    let compact = compact_token_swarm_cpu(&tok_u, &tokens, &mut visible);
    assert_eq!(compact.total_visible, 0);
    assert_eq!(compact.culled_frustum, 1);
}

#[test]
fn dispatch_dims_and_buffer_sizing_reject_zero_and_overflow() {
    assert_eq!(
        validate_dispatch_dims_pure(0, 1, 1),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' })
    );
    assert_eq!(
        validate_dispatch_dims_pure(1, WEBGPU_MAX_WORKGROUPS_PER_DIM + 1, 1),
        Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'Y',
            value: WEBGPU_MAX_WORKGROUPS_PER_DIM + 1,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        })
    );
    assert_eq!(checked_buffer_bytes_pure(16, 0, MAX_BUFFER_BYTES), None);
    assert_eq!(
        validate_buffer_bytes_pure(u64::MAX, 4),
        Err(ComputeDispatchBoundsError::BufferSizeOverflow)
    );
    assert_eq!(
        validate_buffer_bytes_pure(MAX_BUFFER_BYTES + 1, 1),
        Err(ComputeDispatchBoundsError::BufferTooLarge {
            bytes: MAX_BUFFER_BYTES + 1,
            max: MAX_BUFFER_BYTES,
        })
    );
}
