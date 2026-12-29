#![forbid(unsafe_code)]

use ef_virtual_geometry::{
    CameraView, MAX_LOD_LEVEL, MeshInput, MeshletDag, VirtualGeomBoundsError,
    clamp_cluster_index_pure, clamp_lod_level_pure, is_lod_transition_monotonic_pure,
    select_lod_cut, validate_cluster_index,
};

#[test]
fn meshlet_dag_and_lod_cut_reject_non_finite_inputs() {
    let mut mesh = MeshInput::build_procedural_grid(8, 8, 1.0, 0.25).expect("grid");
    mesh.vertices[0][0] = f32::INFINITY;
    assert!(MeshletDag::build("inf_grid", &mesh).is_err());

    let clean = MeshInput::build_procedural_grid(16, 16, 1.0, 0.25).expect("clean grid");
    let dag = MeshletDag::build("clean_dag", &clean).expect("clean dag");
    let cam = CameraView::default();
    assert!(select_lod_cut(&dag, &cam, f32::NAN).is_err());
    assert!(select_lod_cut(&dag, &cam, f32::INFINITY).is_err());
    assert!(select_lod_cut(&dag, &cam, -1.0).is_err());

    let bad_cam = CameraView {
        position: [f32::NAN, 0.0, 0.0],
        ..CameraView::default()
    };
    assert!(select_lod_cut(&dag, &bad_cam, 1.0).is_err());
}

#[test]
fn lod_level_and_cluster_index_bounds_fail_closed() {
    assert_eq!(clamp_lod_level_pure(u8::MAX), MAX_LOD_LEVEL);
    assert!(is_lod_transition_monotonic_pure(MAX_LOD_LEVEL, 0));
    assert!(!is_lod_transition_monotonic_pure(0, 1));
    assert!(!is_lod_transition_monotonic_pure(MAX_LOD_LEVEL + 1, 0));

    assert_eq!(clamp_cluster_index_pure(5, 0), None);
    assert_eq!(clamp_cluster_index_pure(10, 4), Some(3));
    assert_eq!(
        validate_cluster_index(0, 0),
        Err(VirtualGeomBoundsError::EmptyClusterPool)
    );
    assert!(matches!(
        validate_cluster_index(4, 4),
        Err(VirtualGeomBoundsError::ClusterIndexOutOfBounds {
            index: 4,
            cluster_count: 4
        })
    ));
}
