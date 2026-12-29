//! G148.48 E2E tests for `ef-gpu-compute-kernels`: workgroup and buffer byte
//! bounds (zero-count, overflow, alignment) and NaN/Inf acoustic ray guards.

#![forbid(unsafe_code)]

use ef_gpu_compute_kernels::{
    AcousticBatchUniforms, AcousticRayGpu, AcousticRayResultGpu, ComputeDispatchBoundsError,
    MAX_BUFFER_BYTES, WEBGPU_MAX_WORKGROUPS_PER_DIM, WORKGROUP_SIZE_X, checked_buffer_bytes_pure,
    dispatch_groups_checked_for, trace_acoustic_ray_batch_cpu, validate_all_kernels,
};

#[test]
fn compute_kernel_dispatch_and_buffer_bounds_fail_closed() {
    assert_eq!(checked_buffer_bytes_pure(0, 16, MAX_BUFFER_BYTES), Some(0));
    assert_eq!(checked_buffer_bytes_pure(16, 0, MAX_BUFFER_BYTES), None);
    assert_eq!(
        checked_buffer_bytes_pure(u64::MAX, 16, MAX_BUFFER_BYTES),
        None
    );
    assert_eq!(
        checked_buffer_bytes_pure(MAX_BUFFER_BYTES + 1, 1, MAX_BUFFER_BYTES),
        None
    );

    assert_eq!(
        dispatch_groups_checked_for(0),
        Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' })
    );
    let max_ok = WEBGPU_MAX_WORKGROUPS_PER_DIM * WORKGROUP_SIZE_X;
    assert_eq!(
        dispatch_groups_checked_for(max_ok),
        Ok(WEBGPU_MAX_WORKGROUPS_PER_DIM)
    );
    assert!(dispatch_groups_checked_for(u32::MAX).is_err());

    let suite = validate_all_kernels().expect("all compute kernels valid");
    assert_eq!(suite.entries.len(), 4);
}

#[test]
fn acoustic_ray_cpu_reference_stays_finite_on_nan_inf_inputs() {
    let uniforms = AcousticBatchUniforms {
        ray_count: 2,
        aabb_count: 0,
        tri_count: 0,
        flags: 0,
        t_min: 0.001,
        air_coeff_low: 0.001,
        air_coeff_mid: 0.005,
        air_coeff_high: 0.02,
    };
    let rays = [
        AcousticRayGpu {
            origin_tmin: [f32::NAN, 0.0, 0.0, 0.0],
            target_tmax: [1.0, f32::INFINITY, 0.0, 50.0],
        },
        AcousticRayGpu {
            origin_tmin: [0.0, 1.0, 0.0, 0.01],
            target_tmax: [0.0, 1.0, 0.0, 50.0],
        },
    ];
    let mut results = [AcousticRayResultGpu::default(); 2];
    trace_acoustic_ray_batch_cpu(&uniforms, &rays, &[], &[], &mut results);
    for res in &results {
        assert!(res.attenuation_avg.iter().all(|x| x.is_finite()));
        assert!(res.hit_dist.is_finite());
    }
}
