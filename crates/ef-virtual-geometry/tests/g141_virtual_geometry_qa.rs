//! Wave G141 QA integration tests for `ef-virtual-geometry`.
//!
//! Covers cluster DAG bounds and monotonic LOD refinement, triangle/streaming
//! pool budget clamping, non-finite geometry guards, and deterministic digests.
#![forbid(unsafe_code)]

use ef_virtual_geometry::{
    BoundingSphere, CLUSTER_PAGE_BYTES, CameraView, ClusterResidencyPool, DEFAULT_MAX_SSE_PX,
    MAX_CLUSTER_TRIS, MAX_LOD_LEVEL, MAX_TRIANGLE_BUDGET, MIN_CLUSTER_TRIS, MeshInput, MeshletDag,
    TriangleBudgetState, VirtualGeomBoundsError, VirtualGeometryError, VirtualGeometryReport,
    allocate_triangles_bounded_pure, checked_cluster_tris_pure, clamp_cluster_index_pure,
    clamp_lod_level_pure, is_lod_transition_monotonic_pure, run_virtual_geometry_showcase,
    select_lod_cut, validate_cluster_index,
};

#[test]
fn cluster_dag_bounds_and_lod_monotonicity_hold() {
    assert_eq!(clamp_lod_level_pure(u8::MAX), MAX_LOD_LEVEL);
    assert!(is_lod_transition_monotonic_pure(MAX_LOD_LEVEL, 0));
    assert!(is_lod_transition_monotonic_pure(2, 2));
    assert!(!is_lod_transition_monotonic_pure(2, 3));
    assert!(!is_lod_transition_monotonic_pure(MAX_LOD_LEVEL + 1, 0));

    assert_eq!(clamp_cluster_index_pure(0, 0), None);
    assert_eq!(clamp_cluster_index_pure(u32::MAX, 16), Some(15));
    assert_eq!(
        validate_cluster_index(0, 0),
        Err(VirtualGeomBoundsError::EmptyClusterPool)
    );
    assert_eq!(
        validate_cluster_index(16, 16),
        Err(VirtualGeomBoundsError::ClusterIndexOutOfBounds {
            index: 16,
            cluster_count: 16,
        })
    );
    assert_eq!(
        checked_cluster_tris_pure(u32::MAX, u32::MAX),
        Some(u64::from(u32::MAX) * u64::from(u32::MAX))
    );

    let mesh = MeshInput::build_procedural_grid(24, 24, 0.75, 1.0).expect("grid");
    let dag = MeshletDag::build("g141_dag", &mesh).expect("dag");
    assert!(dag.validate_dag().is_ok());
    assert!(dag.level_count >= 2);
    for cluster in &dag.clusters {
        assert!((MIN_CLUSTER_TRIS..=MAX_CLUSTER_TRIS).contains(&(cluster.triangle_count as usize)));
        for &child_id in &cluster.child_ids {
            let child = &dag.clusters[child_id as usize];
            assert!(is_lod_transition_monotonic_pure(
                u8::try_from(cluster.lod_level).expect("lod fits u8"),
                u8::try_from(child.lod_level).expect("child lod fits u8"),
            ));
            assert!(cluster.error + 1.0e-6 >= child.error);
            assert!(cluster.bounds.contains_sphere(&child.bounds, 1.0e-3));
        }
    }

    // Non-finite and negative radii must fail closed.
    let mut bad_nan = dag.clone();
    bad_nan.clusters[0].bounds.radius = f32::NAN;
    assert!(matches!(
        bad_nan.validate_dag(),
        Err(VirtualGeometryError::NonFiniteValue(_))
    ));
    let mut bad_neg = dag.clone();
    bad_neg.clusters[0].bounds.radius = -0.5;
    assert!(matches!(
        bad_neg.validate_dag(),
        Err(VirtualGeometryError::InvalidInput(_))
    ));
    let bad_sphere = BoundingSphere {
        center: [0.0, f32::INFINITY, 0.0],
        radius: 1.0,
    };
    assert!(bad_sphere.validate().is_err());

    // Non-finite grid inputs fail closed.
    assert!(MeshInput::build_procedural_grid(8, 8, f32::NAN, 1.0).is_err());
    assert!(MeshInput::build_procedural_grid(8, 8, 1.0, f32::INFINITY).is_err());
    assert!(MeshInput::build_procedural_grid(8, 8, -1.0, 1.0).is_err());
    assert!(MeshInput::build_procedural_grid(8, 8, 1.0, -0.5).is_err());
}

#[test]
fn streaming_triangle_budget_and_residency_pool_clamping() {
    let budget = TriangleBudgetState::new(u64::MAX);
    assert_eq!(budget.budget(), MAX_TRIANGLE_BUDGET);

    let (next, granted, admitted) = allocate_triangles_bounded_pure(500, 400, 128);
    assert_eq!(next, 400);
    assert_eq!(granted, 0);
    assert!(!admitted);

    let (next_max, granted_max, admitted_max) = allocate_triangles_bounded_pure(0, 100, u64::MAX);
    assert_eq!(next_max, 0);
    assert_eq!(granted_max, 0);
    assert!(!admitted_max);

    let mut small = TriangleBudgetState::new(200);
    assert!(small.try_draw_cluster(128));
    assert!(!small.try_draw_cluster(128));
    assert!(small.is_within_budget());
    assert_eq!(small.drawn(), 128);
    assert_eq!(small.accepted_clusters(), 1);
    assert_eq!(small.culled_clusters(), 1);
    small.reset_frame();
    assert_eq!(small.drawn(), 0);
    assert_eq!(small.budget(), 200);

    let mut pool = ClusterResidencyPool::new(3).expect("pool");
    pool.begin_frame().expect("begin 0");
    for cid in 0..6u32 {
        let h = pool
            .request_cluster(cid, 4_096)
            .expect("demand-paged request");
        assert_eq!(h.byte_offset % CLUSTER_PAGE_BYTES, 0);
    }
    pool.end_frame().expect("end 0");
    let stats = pool.stats();
    assert_eq!(stats.resident_pages, 3);
    assert_eq!(stats.evictions, 3);
    assert!(stats.conservation_ok);
    assert!(pool.checked_slice_range(5, u64::MAX, 1).is_err());
    assert!(pool.checked_slice_range(5, 4_096, 1).is_err());
}

#[test]
fn vgeom_dag_cut_and_showcase_digests_are_deterministic() {
    let mesh_a = MeshInput::build_procedural_grid(16, 16, 1.0, 1.0).expect("mesh a");
    let mesh_b = MeshInput::build_procedural_grid(16, 16, 1.0, 2.0).expect("mesh b");
    let dag_a1 = MeshletDag::build("terrain", &mesh_a).expect("dag a1");
    let dag_a2 = MeshletDag::build("terrain", &mesh_a).expect("dag a2");
    let dag_b = MeshletDag::build("terrain", &mesh_b).expect("dag b");
    assert_eq!(dag_a1.digest, dag_a2.digest);
    assert_ne!(dag_a1.digest, dag_b.digest);

    let cam = CameraView::default();
    let cut_a = select_lod_cut(&dag_a1, &cam, DEFAULT_MAX_SSE_PX).expect("cut a");
    let cut_b = select_lod_cut(&dag_a2, &cam, DEFAULT_MAX_SSE_PX).expect("cut b");
    assert_eq!(cut_a.cut_digest, cut_b.cut_digest);
    assert_eq!(cut_a.uncut_cluster_ids, cut_b.uncut_cluster_ids);
    assert_eq!(cut_a.visible_cluster_ids, cut_b.visible_cluster_ids);

    let r1 = run_virtual_geometry_showcase();
    let r2 = run_virtual_geometry_showcase();
    assert_eq!(r1, r2);
    let json_a = serde_json::to_string(&r1).expect("ser a");
    let json_b = serde_json::to_string(&r2).expect("ser b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    let decoded: VirtualGeometryReport = serde_json::from_str(&json_a).expect("de");
    assert_eq!(decoded, r1);
}
