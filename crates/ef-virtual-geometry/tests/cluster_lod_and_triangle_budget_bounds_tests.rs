use ef_virtual_geometry::{
    CANONICAL_MAX_CLUSTER_TRIS, CANONICAL_MIN_CLUSTER_TRIS, MAX_LOD_LEVEL, MAX_TRIANGLE_BUDGET,
    TriangleBudgetState, VirtualGeomBoundsError, checked_cluster_tris_pure,
    clamp_cluster_index_pure, clamp_lod_level_pure, is_lod_transition_monotonic_pure,
    validate_cluster_index,
};

#[test]
fn lod_level_clamping_and_cluster_index_bounds() {
    assert_eq!(clamp_lod_level_pure(0), 0);
    assert_eq!(clamp_lod_level_pure(99), MAX_LOD_LEVEL);
    assert!(is_lod_transition_monotonic_pure(3, 2));
    assert!(is_lod_transition_monotonic_pure(3, 3));
    assert!(!is_lod_transition_monotonic_pure(2, 3));
    assert!(!is_lod_transition_monotonic_pure(MAX_LOD_LEVEL + 1, 0));

    assert_eq!(clamp_cluster_index_pure(5, 0), None);
    assert_eq!(clamp_cluster_index_pure(5, 4), Some(3));
    assert_eq!(clamp_cluster_index_pure(2, 4), Some(2));
    assert_eq!(
        validate_cluster_index(0, 0),
        Err(VirtualGeomBoundsError::EmptyClusterPool)
    );
    assert_eq!(
        validate_cluster_index(4, 4),
        Err(VirtualGeomBoundsError::ClusterIndexOutOfBounds {
            index: 4,
            cluster_count: 4,
        })
    );
    assert_eq!(validate_cluster_index(3, 4), Ok(3));
}

#[test]
fn triangle_budget_whole_cluster_culling_and_reset() {
    assert_eq!(
        checked_cluster_tris_pure(10, CANONICAL_MAX_CLUSTER_TRIS),
        Some(10 * u64::from(CANONICAL_MAX_CLUSTER_TRIS))
    );
    assert_eq!(
        TriangleBudgetState::new(u64::MAX).budget(),
        MAX_TRIANGLE_BUDGET
    );

    let mut state = TriangleBudgetState::new(200);
    assert!(state.try_draw_cluster(CANONICAL_MAX_CLUSTER_TRIS)); // 128
    assert_eq!(state.drawn(), u64::from(CANONICAL_MAX_CLUSTER_TRIS));
    assert!(state.try_draw_cluster(CANONICAL_MIN_CLUSTER_TRIS)); // +64 = 192
    assert_eq!(state.drawn(), 192);
    // Whole-cluster cull when headroom (8) < cluster_tris (64).
    assert!(!state.try_draw_cluster(CANONICAL_MIN_CLUSTER_TRIS));
    assert_eq!(state.drawn(), 192);
    assert_eq!(state.accepted_clusters(), 2);
    assert_eq!(state.culled_clusters(), 1);
    assert!(state.is_within_budget());

    state.reset_frame();
    assert_eq!(state.drawn(), 0);
    assert_eq!(state.accepted_clusters(), 0);
    assert_eq!(state.culled_clusters(), 0);
}
