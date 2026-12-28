//! G144 QA audit suite for `ef-gpu-cloth-hair-compute`:
//! zero-frame fail-closed rejection, shader/uniform ABI invariants,
//! multi-frame deterministic CPU fallback stability, and buffer sizing extremes.

#![forbid(unsafe_code)]

use ef_gpu_cloth_hair_compute::{
    CLOTH_CAPSULE_BYTES, CLOTH_UNIFORM_BYTES, CLOTH_VERTEX_BYTES, ClothUniformsGpu,
    ComputeBoundsError, HAIR_NODE_BYTES, HAIR_NODES_PER_STRAND, HAIR_STRAND_COUNT,
    HAIR_UNIFORM_BYTES, HairUniformsGpu, MAX_COMPUTE_BUFFER_BYTES, MAX_HAIR_STRANDS_CAP,
    MAX_SEGMENTS_PER_STRAND_CAP, SCALP_CAPSULE_BYTES, checked_cloth_buffer_bytes,
    checked_hair_buffer_bytes, checked_workgroup_dispatch_pure, run_scene7_cpu_fallback,
    run_scene8_cpu_fallback,
};

#[test]
fn zero_frame_count_and_extreme_buffer_sizes_fail_closed() {
    assert!(run_scene7_cpu_fallback(0).is_err());
    assert!(run_scene8_cpu_fallback(0).is_err());

    assert_eq!(
        ClothUniformsGpu::canonical(0).to_le_bytes().len(),
        CLOTH_UNIFORM_BYTES
    );
    assert_eq!(
        HairUniformsGpu::canonical().to_le_bytes().len(),
        HAIR_UNIFORM_BYTES
    );
    assert_eq!(CLOTH_VERTEX_BYTES % 16, 0);
    assert_eq!(CLOTH_CAPSULE_BYTES % 16, 0);
    assert_eq!(HAIR_NODE_BYTES % 16, 0);
    assert_eq!(SCALP_CAPSULE_BYTES % 16, 0);

    let max_hair = checked_hair_buffer_bytes(MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP)
        .expect("max hair cap fits buffer limit");
    assert!(max_hair <= MAX_COMPUTE_BUFFER_BYTES);
    assert_eq!(
        checked_hair_buffer_bytes(HAIR_STRAND_COUNT, HAIR_NODES_PER_STRAND).expect("canonical"),
        u64::from(HAIR_STRAND_COUNT) * u64::from(HAIR_NODES_PER_STRAND) * HAIR_NODE_BYTES as u64
    );

    assert!(matches!(
        checked_workgroup_dispatch_pure(1, 0),
        Err(ComputeBoundsError::ZeroWorkgroupSize)
    ));
    assert!(matches!(
        checked_cloth_buffer_bytes(u32::MAX, u32::MAX),
        Err(ComputeBoundsError::BufferSizeOverflow)
    ));
}

#[test]
fn multi_frame_cloth_and_hair_fallbacks_stay_bounded_and_deterministic() {
    let c1 = run_scene7_cpu_fallback(6).expect("scene7 6-frame run 1");
    let c2 = run_scene7_cpu_fallback(6).expect("scene7 6-frame run 2");
    assert_eq!(c1.digest, c2.digest);
    assert_eq!(c1.non_finite_count, 0);
    assert_eq!(c1.pinned_vertex_drift, 0.0);
    assert_eq!(c1.leaked_bytes, 0);
    assert!(c1.min_capsule_clearance >= -1.0e-3);
    assert!(c1.passed);

    let h1 = run_scene8_cpu_fallback(6).expect("scene8 6-frame run 1");
    let h2 = run_scene8_cpu_fallback(6).expect("scene8 6-frame run 2");
    assert_eq!(h1.digest, h2.digest);
    assert_eq!(h1.non_finite_count, 0);
    assert_eq!(h1.pinned_root_drift, 0.0);
    assert_eq!(h1.leaked_bytes, 0);
    assert!(h1.max_tangent_norm_err <= 1.0e-3);
    assert!(h1.min_scalp_clearance >= -1.0e-3);
    assert!(h1.passed);
}
