#![forbid(unsafe_code)]
//! CPU-only end-to-end invariant tests for `ef-gpu-cloth-hair-compute`:
//! workgroup/strand/buffer `u32::MAX`/`u64::MAX` overflow rejection,
//! extreme non-finite/huge vertex sanitization in CPU reference solvers,
//! and zero-leak CPU fallback verification for Scenes 7 and 8.
//! Does not touch live GPU adapters.

use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, CLOTH_VERTEX_BYTES, ClothVertexGpu, ComputeBoundsError,
    HAIR_NODE_BYTES, HAIR_NODES_PER_STRAND, HAIR_STRAND_COUNT, HairNodeGpu,
    MAX_COMPUTE_BUFFER_BYTES, MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP,
    MAX_WEBGPU_WORKGROUPS_PER_DIM, build_canonical_cloth_scene, build_canonical_hair_scene,
    canonical_scene_dispatch_budget, checked_buffer_bytes_pure, checked_cloth_buffer_bytes,
    checked_hair_buffer_bytes, checked_workgroup_dispatch_pure, clamp_strand_segments_pure,
    clamp_workgroup_dispatch_pure, execute_cloth_cpu_reference, execute_hair_cpu_reference,
    run_scene7_cpu_fallback, run_scene8_cpu_fallback,
};

#[test]
fn dispatch_strand_and_u64_max_buffer_bounds_fail_closed() {
    assert_eq!(
        clamp_workgroup_dispatch_pure(u32::MAX, 0),
        MAX_WEBGPU_WORKGROUPS_PER_DIM
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(64, 0),
        Err(ComputeBoundsError::ZeroWorkgroupSize)
    );
    assert!(matches!(
        checked_workgroup_dispatch_pure(u32::MAX, 1),
        Err(ComputeBoundsError::DispatchExceedsWebGpuLimit { .. })
    ));

    let (strands, segs) = clamp_strand_segments_pure(u32::MAX, u32::MAX);
    assert_eq!(strands, MAX_HAIR_STRANDS_CAP);
    assert_eq!(segs, MAX_SEGMENTS_PER_STRAND_CAP);

    assert_eq!(
        checked_buffer_bytes_pure(
            u64::MAX,
            CLOTH_VERTEX_BYTES as u64,
            MAX_COMPUTE_BUFFER_BYTES
        ),
        None
    );
    assert_eq!(
        checked_buffer_bytes_pure(u64::MAX, HAIR_NODE_BYTES as u64, MAX_COMPUTE_BUFFER_BYTES),
        None
    );
    assert!(checked_cloth_buffer_bytes(u32::MAX, u32::MAX).is_err());
    assert!(checked_hair_buffer_bytes(MAX_HAIR_STRANDS_CAP + 1, 8).is_err());
    assert!(checked_hair_buffer_bytes(32, MAX_SEGMENTS_PER_STRAND_CAP + 1).is_err());

    let budget = canonical_scene_dispatch_budget(CLOTH_GRID_WIDTH, CLOTH_GRID_HEIGHT)
        .expect("canonical dispatch budget");
    assert!(budget.cloth_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
    assert!(budget.hair_buffer_bytes <= MAX_COMPUTE_BUFFER_BYTES);
}

#[test]
fn cpu_reference_solvers_sanitize_extreme_and_non_finite_state() {
    let (_panel, cloth_cap) = build_canonical_cloth_scene().expect("cloth scene");
    let cloth_count = (CLOTH_GRID_WIDTH * CLOTH_GRID_HEIGHT) as usize;
    let mut cloth_verts = vec![
        ClothVertexGpu {
            pos: [1.0e25, f32::NAN, f32::INFINITY],
            inv_mass: 1.0,
            prev_pos: [f32::NEG_INFINITY, 1.0e25, 0.0],
            pin_mask: 0.0,
            vel: [0.0; 3],
            max_error: 0.0,
        };
        cloth_count
    ];
    cloth_verts[0].pin_mask = 1.0;
    cloth_verts[0].inv_mass = 0.0;
    let cloth_out = execute_cloth_cpu_reference(&cloth_verts, cloth_cap, 2);
    for v in &cloth_out {
        assert!(v.pos.iter().all(|c| c.is_finite()));
        assert!(v.prev_pos.iter().all(|c| c.is_finite()));
        assert!(v.vel.iter().all(|c| c.is_finite()));
        assert!(v.max_error.is_finite());
    }

    let (_strands, hair_cap) = build_canonical_hair_scene().expect("hair scene");
    let hair_count = (HAIR_STRAND_COUNT * HAIR_NODES_PER_STRAND) as usize;
    let mut hair_nodes = vec![
        HairNodeGpu {
            pos: [1.0e25, f32::NAN, f32::NEG_INFINITY],
            inv_mass: 1.0,
            prev_pos: [f32::INFINITY, 1.0e25, 0.0],
            radius: 0.003,
            tangent: [0.0, -1.0, 0.0],
            length_error: 0.0,
        };
        hair_count
    ];
    for s in 0..(HAIR_STRAND_COUNT as usize) {
        hair_nodes[s * (HAIR_NODES_PER_STRAND as usize)].inv_mass = 0.0;
    }
    let hair_out = execute_hair_cpu_reference(&hair_nodes, hair_cap, 2);
    for n in &hair_out {
        assert!(n.pos.iter().all(|c| c.is_finite()));
        assert!(n.prev_pos.iter().all(|c| c.is_finite()));
        assert!(n.tangent.iter().all(|c| c.is_finite()));
        assert!(n.length_error.is_finite());
    }
}

#[test]
fn cpu_fallback_scenes_pass_with_zero_leaks_and_zero_non_finite() {
    assert!(run_scene7_cpu_fallback(0).is_err());
    assert!(run_scene8_cpu_fallback(0).is_err());

    let cloth = run_scene7_cpu_fallback(4).expect("scene 7 cpu fallback");
    assert!(cloth.passed);
    assert_eq!(cloth.non_finite_count, 0);
    assert_eq!(cloth.leaked_bytes, 0);
    assert_eq!(cloth.pinned_vertex_drift, 0.0);

    let hair = run_scene8_cpu_fallback(4).expect("scene 8 cpu fallback");
    assert!(hair.passed);
    assert_eq!(hair.non_finite_count, 0);
    assert_eq!(hair.leaked_bytes, 0);
    assert_eq!(hair.pinned_root_drift, 0.0);
}
