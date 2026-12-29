//! G142.26 QA suite for `ef-virtual-geometry`.
//!
//! Covers exhaustive `MeshletDag::validate_dag` structural rejections
//! (empty/overflow levels, dense-id mismatch, non-decreasing LOD/cycle edge,
//! non-monotonic error, broken reciprocal parent link, forged root/leaf lists),
//! deterministic LRU eviction ordering, and `select_lod_cut` SSE guards.

#![forbid(unsafe_code)]

use ef_virtual_geometry::{
    CLUSTER_PAGE_BYTES, CameraView, ClusterResidencyPool, MAX_DAG_LEVELS, MeshInput, MeshletDag,
    VirtualGeometryError, select_lod_cut,
};

#[test]
fn dag_validator_rejects_broken_links_non_monotonic_lod_and_bad_roots() {
    let mesh = MeshInput::build_procedural_grid(24, 24, 0.75, 1.0).expect("grid");
    let valid = MeshletDag::build("g142_dag", &mesh).expect("valid dag");
    assert!(valid.validate_dag().is_ok());

    // Empty clusters.
    let mut empty = valid.clone();
    empty.clusters.clear();
    assert!(matches!(
        empty.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Invalid level_count (0 and > MAX_DAG_LEVELS).
    let mut lc_zero = valid.clone();
    lc_zero.level_count = 0;
    assert!(matches!(
        lc_zero.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));
    let mut lc_over = valid.clone();
    lc_over.level_count = (MAX_DAG_LEVELS as u32) + 1;
    assert!(matches!(
        lc_over.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Dense index mismatch.
    let mut bad_id = valid.clone();
    bad_id.clusters[0].id = 999;
    assert!(matches!(
        bad_id.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Find a parent node with children (LOD > 0).
    let parent_idx = valid
        .clusters
        .iter()
        .position(|c| c.lod_level > 0 && !c.child_ids.is_empty())
        .expect("dag has parent cluster");
    let child_idx = valid.clusters[parent_idx].child_ids[0] as usize;

    // Tail cluster flag illegally set on non-LOD-0 parent.
    let mut bad_tail = valid.clone();
    bad_tail.clusters[parent_idx].is_tail_cluster = true;
    assert!(matches!(
        bad_tail.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Out-of-bounds child id.
    let mut oob_child = valid.clone();
    oob_child.clusters[parent_idx].child_ids[0] = u32::MAX;
    assert!(matches!(
        oob_child.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Non-strictly-decreasing LOD edge (self-loop / cycle risk).
    let mut bad_lod = valid.clone();
    bad_lod.clusters[parent_idx].child_ids[0] = parent_idx as u32;
    assert!(matches!(
        bad_lod.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Non-monotonic simplification error (parent error < child error).
    let mut bad_err = valid.clone();
    bad_err.clusters[parent_idx].error = 0.0;
    assert!(matches!(
        bad_err.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Missing reciprocal parent link on child.
    let mut missing_parent = valid.clone();
    missing_parent.clusters[child_idx].parent_ids.clear();
    assert!(matches!(
        missing_parent.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Root cluster with parent_error set.
    let root_idx = valid.root_ids[0] as usize;
    let mut bad_root = valid.clone();
    bad_root.clusters[root_idx].parent_error = Some(1.0);
    assert!(matches!(
        bad_root.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));

    // Mismatched root_ids / leaf_ids.
    let mut bad_roots = valid.clone();
    bad_roots.root_ids.clear();
    assert!(matches!(
        bad_roots.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));
    let mut bad_leaves = valid;
    bad_leaves.leaf_ids.pop();
    assert!(matches!(
        bad_leaves.validate_dag(),
        Err(VirtualGeometryError::DagInvariant(_))
    ));
}

#[test]
fn residency_pool_lru_eviction_order_and_zero_capacity_guard() {
    assert!(ClusterResidencyPool::new(0).is_err());

    let mut pool = ClusterResidencyPool::new(3).expect("pool of 3");
    // Frame 1: load clusters 0, 1, 2.
    pool.begin_frame().expect("begin 1");
    let _ = pool.request_cluster(0, 1_024).expect("load 0");
    let _ = pool.request_cluster(1, 1_024).expect("load 1");
    let _ = pool.request_cluster(2, 1_024).expect("load 2");
    pool.end_frame().expect("end 1");

    // Frame 2: touch cluster 0 so cluster 1 becomes LRU.
    pool.begin_frame().expect("begin 2");
    let h0 = pool.request_cluster(0, 2_048).expect("touch 0");
    assert_eq!(h0.byte_offset % CLUSTER_PAGE_BYTES, 0);
    assert_eq!(pool.stats().hits, 1);
    pool.end_frame().expect("end 2");

    // Frame 3: requesting cluster 3 must evict cluster 1 (NOT cluster 0).
    pool.begin_frame().expect("begin 3");
    let _ = pool.request_cluster(3, 1_024).expect("load 3");
    assert!(pool.stats().evictions >= 1);
    assert!(pool.stats().conservation_ok);
    // Touching cluster 0 must still be a cache hit (hits increments from 1 -> 2).
    let _ = pool.request_cluster(0, 1_024).expect("hit 0");
    assert_eq!(pool.stats().hits, 2);
    // Reject invalid payload sizes (0 and > CLUSTER_PAGE_BYTES).
    assert!(pool.request_cluster(9, 0).is_err());
    assert!(pool.request_cluster(9, CLUSTER_PAGE_BYTES + 1).is_err());
    pool.end_frame().expect("end 3");
}

#[test]
fn dag_cut_rejects_bad_sse_and_conserves_leaf_triangles() {
    let mesh = MeshInput::build_procedural_grid(16, 16, 1.0, 1.0).expect("grid");
    let expected_tris = mesh.indices.len() as u64;
    let dag = MeshletDag::build("sse_guard", &mesh).expect("dag");
    assert_eq!(dag.leaf_triangle_count(), expected_tris);

    let cam = CameraView::default();
    for bad_sse in [0.0_f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(select_lod_cut(&dag, &cam, bad_sse).is_err());
    }
}
