#![forbid(unsafe_code)]

use ef_virtual_geometry::{
    CANONICAL_MAX_CLUSTER_TRIS, CANONICAL_MIN_CLUSTER_TRIS, MAX_CLUSTERS_CAP, MAX_LOD_LEVEL,
    MAX_TRIANGLE_BUDGET, TriangleBudgetState, allocate_triangles_bounded_pure,
    checked_cluster_tris_pure, clamp_cluster_index_pure, clamp_lod_level_pure,
    is_lod_transition_monotonic_pure, run_virtual_geometry_showcase, validate_cluster_index_pure,
};

#[test]
fn lod_and_cluster_index_bounds_handle_extremes() {
    assert_eq!(clamp_lod_level_pure(u8::MAX), MAX_LOD_LEVEL);
    assert_eq!(clamp_lod_level_pure(0), 0);
    assert!(is_lod_transition_monotonic_pure(MAX_LOD_LEVEL, 0));
    assert!(!is_lod_transition_monotonic_pure(1, 2));
    assert!(!is_lod_transition_monotonic_pure(MAX_LOD_LEVEL + 1, 0));

    assert_eq!(clamp_cluster_index_pure(0, 0), None);
    assert_eq!(clamp_cluster_index_pure(u32::MAX, 0), None);
    assert_eq!(
        clamp_cluster_index_pure(u32::MAX, MAX_CLUSTERS_CAP),
        Some(MAX_CLUSTERS_CAP - 1)
    );
    assert!(!validate_cluster_index_pure(0, 0));
    assert!(!validate_cluster_index_pure(
        MAX_CLUSTERS_CAP,
        MAX_CLUSTERS_CAP
    ));
    assert!(validate_cluster_index_pure(
        MAX_CLUSTERS_CAP - 1,
        MAX_CLUSTERS_CAP
    ));
}

#[test]
fn triangle_budget_allocation_is_overflow_safe_and_bounded() {
    const {
        assert!(CANONICAL_MIN_CLUSTER_TRIS >= 1);
        assert!(CANONICAL_MAX_CLUSTER_TRIS >= CANONICAL_MIN_CLUSTER_TRIS);
    }
    assert_eq!(
        checked_cluster_tris_pure(u32::MAX, u32::MAX),
        Some(u64::from(u32::MAX) * u64::from(u32::MAX))
    );

    let (drawn, granted, admitted) = allocate_triangles_bounded_pure(u64::MAX, 1_000, 1);
    assert_eq!(drawn, 1_000);
    assert_eq!(granted, 0);
    assert!(!admitted);

    let (drawn2, granted2, admitted2) = allocate_triangles_bounded_pure(900, 1_000, u64::MAX);
    assert_eq!(drawn2, 900);
    assert_eq!(granted2, 0);
    assert!(!admitted2);

    let (drawn3, granted3, admitted3) = allocate_triangles_bounded_pure(900, 1_000, 100);
    assert_eq!(drawn3, 1_000);
    assert_eq!(granted3, 100);
    assert!(admitted3);

    let mut state = TriangleBudgetState::new(u64::MAX);
    assert_eq!(state.budget(), MAX_TRIANGLE_BUDGET);
    assert!(state.try_draw_cluster(CANONICAL_MAX_CLUSTER_TRIS));
    assert!(state.is_within_budget());
    state.reset_frame();
    assert_eq!(state.drawn(), 0);
    assert_eq!(state.accepted_clusters(), 0);
    assert_eq!(state.culled_clusters(), 0);
}

#[test]
fn virtual_geometry_showcase_runs_deterministically_on_cpu() {
    let first = run_virtual_geometry_showcase();
    let second = run_virtual_geometry_showcase();
    assert_eq!(first, second);
    assert!(first.dag_cluster_count > 0);
    assert_eq!(first.far_field_kv_cache_bytes, 0);
}
