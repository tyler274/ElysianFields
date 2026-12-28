//! Focused audit regression tests for `ef-gpu-cloth-hair-compute`.
//!
//! Covers short-slice no-panic guards, NaN/Inf vertex and hair-node sanitization,
//! exact overflow vs cap error discrimination in `canonical_scene_dispatch_budget`,
//! and deterministic CPU fallback finiteness/leak contracts.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::BodyCapsule;
use ef_gpu_cloth_hair_compute::{
    CLOTH_GRID_HEIGHT, CLOTH_GRID_WIDTH, CLOTH_VERTEX_BYTES, ClothVertexGpu, ComputeBoundsError,
    HAIR_NODES_PER_STRAND, HAIR_STRAND_COUNT, HairNodeGpu, MAX_COMPUTE_BUFFER_BYTES,
    MAX_HAIR_STRANDS_CAP, MAX_SEGMENTS_PER_STRAND_CAP, MAX_WEBGPU_WORKGROUPS_PER_DIM,
    canonical_scene_dispatch_budget, checked_hair_buffer_bytes, checked_workgroup_dispatch_pure,
    execute_cloth_cpu_reference, execute_hair_cpu_reference, run_scene7_cpu_fallback,
    run_scene8_cpu_fallback,
};

fn default_capsule() -> BodyCapsule {
    BodyCapsule {
        center_a: [0.0, 1.0, 0.0],
        center_b: [0.0, 1.2, 0.0],
        radius: 0.1,
    }
}

#[test]
fn canonical_dispatch_budget_reports_exact_overflow_vs_cap_errors() {
    assert_eq!(
        canonical_scene_dispatch_budget(u32::MAX, u32::MAX),
        Err(ComputeBoundsError::BufferSizeOverflow)
    );

    let big_dim = 65_536_u32;
    let big_bytes = (big_dim as u64) * (big_dim as u64) * (CLOTH_VERTEX_BYTES as u64);
    assert_eq!(
        canonical_scene_dispatch_budget(big_dim, big_dim),
        Err(ComputeBoundsError::BufferSizeExceedsCap {
            bytes: big_bytes,
            max_bytes: MAX_COMPUTE_BUFFER_BYTES,
        })
    );

    assert_eq!(
        checked_workgroup_dispatch_pure(128, 0),
        Err(ComputeBoundsError::ZeroWorkgroupSize)
    );
    assert_eq!(
        checked_workgroup_dispatch_pure(MAX_WEBGPU_WORKGROUPS_PER_DIM + 1, 1),
        Err(ComputeBoundsError::DispatchExceedsWebGpuLimit {
            groups: MAX_WEBGPU_WORKGROUPS_PER_DIM + 1,
            max_groups: MAX_WEBGPU_WORKGROUPS_PER_DIM,
        })
    );
    assert_eq!(
        checked_hair_buffer_bytes(MAX_HAIR_STRANDS_CAP + 1, 1),
        Err(ComputeBoundsError::StrandCountExceedsCap {
            strands: MAX_HAIR_STRANDS_CAP + 1,
            max_strands: MAX_HAIR_STRANDS_CAP,
        })
    );
    assert_eq!(
        checked_hair_buffer_bytes(1, MAX_SEGMENTS_PER_STRAND_CAP + 1),
        Err(ComputeBoundsError::SegmentsPerStrandExceedsCap {
            segments: MAX_SEGMENTS_PER_STRAND_CAP + 1,
            max_segments: MAX_SEGMENTS_PER_STRAND_CAP,
        })
    );
}

#[test]
fn cpu_reference_solvers_handle_short_slices_without_panicking() {
    let cap = default_capsule();

    let short_cloth = vec![ClothVertexGpu {
        pos: [0.0, 1.4, 0.0],
        inv_mass: 1.0,
        prev_pos: [0.0, 1.4, 0.0],
        pin_mask: 0.0,
        vel: [0.0; 3],
        max_error: 0.0,
    }];
    let out_cloth = execute_cloth_cpu_reference(&short_cloth, cap, 2);
    assert_eq!(out_cloth.len(), short_cloth.len());
    assert_eq!(out_cloth[0], short_cloth[0]);

    let short_hair = vec![HairNodeGpu {
        pos: [0.0, 1.6, 0.0],
        inv_mass: 0.0,
        prev_pos: [0.0, 1.6, 0.0],
        radius: 0.004,
        tangent: [0.0, -1.0, 0.0],
        length_error: 0.0,
    }];
    let out_hair = execute_hair_cpu_reference(&short_hair, cap, 2);
    assert_eq!(out_hair.len(), short_hair.len());
    assert_eq!(out_hair[0], short_hair[0]);
}

#[test]
fn cpu_reference_solvers_sanitize_non_finite_positions_without_poisoning() {
    let cap = default_capsule();

    let cloth_len = (CLOTH_GRID_WIDTH * CLOTH_GRID_HEIGHT) as usize;
    let mut cloth = vec![
        ClothVertexGpu {
            pos: [0.1, 1.4, 0.0],
            inv_mass: 1.0,
            prev_pos: [0.1, 1.4, 0.0],
            pin_mask: 0.0,
            vel: [0.0; 3],
            max_error: 0.0,
        };
        cloth_len
    ];
    for v in cloth.iter_mut().take(CLOTH_GRID_WIDTH as usize) {
        v.inv_mass = 0.0;
        v.pin_mask = 1.0;
    }
    cloth[CLOTH_GRID_WIDTH as usize + 3].pos = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    cloth[CLOTH_GRID_WIDTH as usize + 3].prev_pos = [f32::NAN, 1.0, f32::INFINITY];
    cloth[CLOTH_GRID_WIDTH as usize + 3].inv_mass = f32::NAN;
    let cloth_out = execute_cloth_cpu_reference(&cloth, cap, 2);
    assert_eq!(cloth_out.len(), cloth_len);
    for (idx, v) in cloth_out.iter().enumerate() {
        assert!(
            v.pos.iter().all(|c| c.is_finite())
                && v.prev_pos.iter().all(|c| c.is_finite())
                && v.vel.iter().all(|c| c.is_finite())
                && v.inv_mass.is_finite()
                && v.pin_mask.is_finite()
                && v.max_error.is_finite(),
            "non-finite cloth vertex at index {idx}: {v:?}"
        );
    }

    let hair_len = (HAIR_STRAND_COUNT * HAIR_NODES_PER_STRAND) as usize;
    let mut hair = vec![
        HairNodeGpu {
            pos: [0.0, 1.6, 0.15],
            inv_mass: 1.0,
            prev_pos: [0.0, 1.6, 0.15],
            radius: 0.002,
            tangent: [0.0, -1.0, 0.0],
            length_error: 0.0,
        };
        hair_len
    ];
    for s in 0..(HAIR_STRAND_COUNT as usize) {
        hair[s * (HAIR_NODES_PER_STRAND as usize)].inv_mass = 0.0;
    }
    hair[0].pos = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    hair[1].pos = [f32::INFINITY, f32::NAN, 0.2];
    hair[1].prev_pos = [f32::NEG_INFINITY, f32::NAN, 0.2];
    hair[1].inv_mass = f32::NAN;
    let hair_out = execute_hair_cpu_reference(&hair, cap, 2);
    assert_eq!(hair_out.len(), hair_len);
    for (idx, n) in hair_out.iter().enumerate() {
        assert!(
            n.pos.iter().all(|c| c.is_finite())
                && n.prev_pos.iter().all(|c| c.is_finite())
                && n.tangent.iter().all(|c| c.is_finite())
                && n.inv_mass.is_finite()
                && n.radius.is_finite()
                && n.length_error.is_finite(),
            "non-finite hair node at index {idx}: {n:?}"
        );
    }
}

#[test]
fn cpu_fallbacks_report_finite_metrics_and_zero_leaks() {
    let s7 = run_scene7_cpu_fallback(1).expect("scene7 1-frame fallback");
    assert!(s7.passed);
    assert_eq!(s7.non_finite_count, 0);
    assert_eq!(s7.leaked_bytes, 0);
    assert_eq!(s7.pinned_vertex_drift, 0.0);
    assert!(s7.max_constraint_error.is_finite());
    assert!(s7.mean_constraint_error.is_finite());
    assert!(serde_json::to_string(&s7).is_ok());

    let s8 = run_scene8_cpu_fallback(1).expect("scene8 1-frame fallback");
    assert!(s8.passed);
    assert_eq!(s8.non_finite_count, 0);
    assert_eq!(s8.leaked_bytes, 0);
    assert_eq!(s8.pinned_root_drift, 0.0);
    assert!(s8.max_segment_length_error.is_finite());
    assert!(s8.mean_segment_length_error.is_finite());
    assert!(s8.max_tangent_norm_err.is_finite());
    assert!(serde_json::to_string(&s8).is_ok());
}
