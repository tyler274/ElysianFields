#![forbid(unsafe_code)]

use ef_virtual_geometry::{
    BoundingSphere, CLUSTER_PAGE_BYTES, CameraView, ClusterResidencyPool, FarFieldThreshold,
    MeshInput, MeshletDag, NormalCone, is_cone_backfacing, select_lod_cut,
};

#[test]
fn camera_projected_error_and_cone_cull_reject_non_finite_values() {
    let cam = CameraView::default();
    let sphere = BoundingSphere {
        center: [0.0, 0.0, 0.0],
        radius: 1.0,
    };
    assert_eq!(cam.projected_error_px(f32::NAN, &sphere), 0.0);
    assert_eq!(cam.projected_error_px(f32::INFINITY, &sphere), 0.0);
    assert_eq!(cam.projected_error_px(f32::NEG_INFINITY, &sphere), 0.0);
    assert_eq!(cam.projected_error_px(-1.0, &sphere), 0.0);
    assert_eq!(cam.projected_error_px(f32::MAX, &sphere), 0.0);

    let bad_sphere = BoundingSphere {
        center: [f32::NAN, 0.0, 0.0],
        radius: 1.0,
    };
    assert_eq!(cam.projected_error_px(1.0, &bad_sphere), 0.0);

    let cone = NormalCone {
        axis: [0.0, 0.0, 1.0],
        cutoff: 0.5,
    };
    assert!(!is_cone_backfacing(cam.position, &bad_sphere, &cone));
    assert!(!is_cone_backfacing(
        [f32::INFINITY, 0.0, 0.0],
        &sphere,
        &cone
    ));

    let bad_cam = CameraView {
        position: [f32::NAN, 0.0, 0.0],
        ..cam
    };
    assert!(bad_cam.validate().is_err());

    let mesh = MeshInput::build_procedural_grid(6, 6, 1.0, 0.25).expect("grid");
    let dag = MeshletDag::build("audit_grid", &mesh).expect("dag");
    assert!(select_lod_cut(&dag, &cam, f32::NAN).is_err());
    assert!(select_lod_cut(&dag, &cam, f32::INFINITY).is_err());
    assert!(select_lod_cut(&dag, &cam, 0.0).is_err());

    let cut = select_lod_cut(&dag, &cam, 1.0).expect("valid cut");
    assert!(cut.max_selected_sse_px.is_finite());
}

#[test]
fn pool_bounds_and_far_field_threshold_fail_closed() {
    assert!(ClusterResidencyPool::new(0).is_err());
    let mut pool = ClusterResidencyPool::new(2).expect("pool");
    pool.begin_frame().expect("begin");
    assert!(pool.request_cluster(1, 0).is_err());
    assert!(pool.request_cluster(1, CLUSTER_PAGE_BYTES + 1).is_err());
    let h1 = pool.request_cluster(1, 1024).expect("load 1");
    assert_eq!(h1.byte_offset % CLUSTER_PAGE_BYTES, 0);
    assert!(pool.checked_slice_range(1, u64::MAX, 1).is_err());
    assert!(pool.checked_slice_range(1, 1024, 1).is_err());
    pool.end_frame().expect("end");
    assert!(pool.stats().conservation_ok);

    let bad_thresh = FarFieldThreshold {
        voxel_cell_size: f32::NAN,
        ..FarFieldThreshold::default()
    };
    assert!(bad_thresh.validate().is_err());
    let inverted = FarFieldThreshold {
        voxel_distance: 200.0,
        dvsm_distance: 100.0,
        ..FarFieldThreshold::default()
    };
    assert!(inverted.validate().is_err());
}
