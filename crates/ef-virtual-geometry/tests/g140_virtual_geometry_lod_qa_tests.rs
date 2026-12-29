#![forbid(unsafe_code)]

use ef_virtual_geometry::{
    CameraView, DEFAULT_MAX_SSE_PX, DEFAULT_TRIANGLE_BUDGET, MAX_LOD_LEVEL, MAX_TRIANGLE_BUDGET,
    MeshInput, MeshletDag, TriangleBudgetState, VirtualGeomBoundsError,
    allocate_triangles_bounded_pure, checked_cluster_tris_pure, clamp_cluster_index_pure,
    clamp_lod_level_pure, is_lod_transition_monotonic_pure, select_lod_cut, validate_cluster_index,
};

fn camera_at(z: f32) -> CameraView {
    CameraView {
        position: [0.0, 12.0, z],
        forward: [0.0, -0.25, 0.9682],
        up: [0.0, 1.0, 0.0],
        fov_y_radians: core::f32::consts::FRAC_PI_3,
        aspect_ratio: 16.0 / 9.0,
        viewport_height_px: 1080,
        near_plane: 0.1,
        far_plane: 1000.0,
    }
}

fn build_qa_dag() -> MeshletDag {
    let mesh = MeshInput::build_procedural_grid(32, 32, 0.75, 1.5).expect("procedural grid");
    MeshletDag::build("g140_qa_terrain", &mesh).expect("meshlet dag")
}

#[test]
fn dag_build_and_cluster_index_bounds_across_levels() {
    let dag = build_qa_dag();
    let cluster_count = u32::try_from(dag.clusters.len()).expect("cluster count fits u32");
    assert!(cluster_count > 0);
    assert_eq!(clamp_cluster_index_pure(0, 0), None);
    assert_eq!(
        validate_cluster_index(0, 0),
        Err(VirtualGeomBoundsError::EmptyClusterPool)
    );
    assert_eq!(
        clamp_cluster_index_pure(u32::MAX, cluster_count),
        Some(cluster_count - 1)
    );
    assert_eq!(
        validate_cluster_index(cluster_count, cluster_count),
        Err(VirtualGeomBoundsError::ClusterIndexOutOfBounds {
            index: cluster_count,
            cluster_count,
        })
    );

    for node in &dag.clusters {
        assert_eq!(validate_cluster_index(node.id, cluster_count), Ok(node.id));
        let lod = u8::try_from(node.lod_level).expect("lod fits u8");
        assert!(lod <= MAX_LOD_LEVEL);
        assert_eq!(clamp_lod_level_pure(lod), lod);
        assert!(checked_cluster_tris_pure(1, node.triangle_count).is_some());

        for &child_id in &node.child_ids {
            assert_eq!(
                validate_cluster_index(child_id, cluster_count),
                Ok(child_id)
            );
            let child = &dag.clusters[child_id as usize];
            let child_lod = u8::try_from(child.lod_level).expect("child lod fits u8");
            assert!(is_lod_transition_monotonic_pure(lod, child_lod));
            assert!(child_lod < lod);
        }
        for &parent_id in &node.parent_ids {
            assert_eq!(
                validate_cluster_index(parent_id, cluster_count),
                Ok(parent_id)
            );
            let parent = &dag.clusters[parent_id as usize];
            let parent_lod = u8::try_from(parent.lod_level).expect("parent lod fits u8");
            assert!(is_lod_transition_monotonic_pure(parent_lod, lod));
            assert!(parent_lod > lod);
        }
    }

    assert_eq!(clamp_lod_level_pure(u8::MAX), MAX_LOD_LEVEL);
    assert!(!is_lod_transition_monotonic_pure(1, 2));
    assert_eq!(
        checked_cluster_tris_pure(u32::MAX, u32::MAX),
        Some(u64::from(u32::MAX) * u64::from(u32::MAX))
    );
}

#[test]
fn lod_cuts_are_deterministic_and_coarser_at_far_distances() {
    let dag = build_qa_dag();
    let cluster_count = u32::try_from(dag.clusters.len()).expect("cluster count fits u32");

    let near = camera_at(-12.0);
    let mid = camera_at(-60.0);
    let far = camera_at(-240.0);

    let near_cut = select_lod_cut(&dag, &near, DEFAULT_MAX_SSE_PX).expect("near cut");
    let near_cut_repeat = select_lod_cut(&dag, &near, DEFAULT_MAX_SSE_PX).expect("near repeat");
    let mid_cut = select_lod_cut(&dag, &mid, DEFAULT_MAX_SSE_PX).expect("mid cut");
    let far_cut = select_lod_cut(&dag, &far, DEFAULT_MAX_SSE_PX).expect("far cut");

    assert_eq!(near_cut.cut_digest, near_cut_repeat.cut_digest);
    assert_eq!(
        near_cut.uncut_cluster_ids,
        near_cut_repeat.uncut_cluster_ids
    );

    for cut in [&near_cut, &mid_cut, &far_cut] {
        assert!(!cut.uncut_cluster_ids.is_empty());
        assert!(cut.max_selected_sse_px.is_finite());
        assert_eq!(cut.stats.selected_count, cut.visible_cluster_ids.len());
        for &cid in cut
            .uncut_cluster_ids
            .iter()
            .chain(cut.visible_cluster_ids.iter())
        {
            assert_eq!(validate_cluster_index(cid, cluster_count), Ok(cid));
        }
    }

    // As the camera pulls back, uncut cluster count must not grow finer (coarser or equal DAG cut).
    assert!(far_cut.uncut_cluster_ids.len() <= mid_cut.uncut_cluster_ids.len());
    assert!(mid_cut.uncut_cluster_ids.len() <= near_cut.uncut_cluster_ids.len());
}

#[test]
fn whole_cluster_triangle_budget_enforced_across_lod_cuts() {
    let dag = build_qa_dag();
    let near_cut = select_lod_cut(&dag, &camera_at(-12.0), DEFAULT_MAX_SSE_PX).expect("near cut");
    let mid_cut = select_lod_cut(&dag, &camera_at(-60.0), DEFAULT_MAX_SSE_PX).expect("mid cut");
    let far_cut = select_lod_cut(&dag, &camera_at(-240.0), DEFAULT_MAX_SSE_PX).expect("far cut");

    for budget_cap in [256_u64, 1_024_u64, DEFAULT_TRIANGLE_BUDGET] {
        let mut state = TriangleBudgetState::new(budget_cap);
        for cut in [&near_cut, &mid_cut, &far_cut] {
            state.reset_frame();
            for &cid in &cut.uncut_cluster_ids {
                let tris = dag.clusters[cid as usize].triangle_count;
                let before = state.drawn();
                let (expected_drawn, granted, admitted) =
                    allocate_triangles_bounded_pure(before, state.budget(), u64::from(tris));
                let actual_admitted = state.try_draw_cluster(tris);
                assert_eq!(actual_admitted, admitted);
                assert_eq!(state.drawn(), expected_drawn);
                if admitted {
                    assert_eq!(granted, u64::from(tris));
                } else {
                    assert_eq!(granted, 0);
                }
            }
            assert!(state.drawn() <= budget_cap);
            assert!(state.is_within_budget());
            assert_eq!(
                state.accepted_clusters() + state.culled_clusters(),
                u64::try_from(cut.uncut_cluster_ids.len()).expect("len fits u64")
            );
        }
    }

    assert_eq!(
        TriangleBudgetState::new(u64::MAX).budget(),
        MAX_TRIANGLE_BUDGET
    );
}
