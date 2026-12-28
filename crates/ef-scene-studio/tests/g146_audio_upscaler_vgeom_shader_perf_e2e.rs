#![forbid(unsafe_code)]

use ef_scene_studio::{
    EfSceneDoc, MAX_CAMERA_FOV_DDEG, MAX_PRESETS, MAX_TIMELINE_MS, MIN_CAMERA_FOV_DDEG,
    MIN_PRESETS, NodeKind, SceneNode, StudioBoundError, Transform3D, clamp_camera_fov_ddeg_pure,
    clamp_preset_slot_pure, clamp_timeline_ms_pure, compute_scene_digest,
    validate_camera_fov_ddeg_pure, validate_preset_slot_pure, validate_scene_doc,
    validate_timeline_ms_pure,
};

#[test]
fn studio_timeline_preset_and_fov_bounds_handle_extremes() {
    assert_eq!(clamp_timeline_ms_pure(u32::MAX), MAX_TIMELINE_MS);
    assert_eq!(
        validate_timeline_ms_pure(MAX_TIMELINE_MS + 1),
        Err(StudioBoundError::TimelineDurationExceeded {
            duration_ms: MAX_TIMELINE_MS + 1,
        })
    );

    assert_eq!(clamp_camera_fov_ddeg_pure(0), MIN_CAMERA_FOV_DDEG);
    assert_eq!(clamp_camera_fov_ddeg_pure(u16::MAX), MAX_CAMERA_FOV_DDEG);
    assert!(validate_camera_fov_ddeg_pure(MIN_CAMERA_FOV_DDEG - 1).is_err());
    assert!(validate_camera_fov_ddeg_pure(MAX_CAMERA_FOV_DDEG + 1).is_err());
    assert!(validate_camera_fov_ddeg_pure(MIN_CAMERA_FOV_DDEG).is_ok());
    assert!(validate_camera_fov_ddeg_pure(MAX_CAMERA_FOV_DDEG).is_ok());

    assert_eq!(clamp_preset_slot_pure(u16::MAX, 0), 0);
    assert_eq!(clamp_preset_slot_pure(u16::MAX, u16::MAX), MAX_PRESETS - 1);
    assert_eq!(
        validate_preset_slot_pure(0, 0),
        Err(StudioBoundError::InvalidPresetCount { preset_count: 0 })
    );
    assert_eq!(
        validate_preset_slot_pure(0, MAX_PRESETS + 1),
        Err(StudioBoundError::InvalidPresetCount {
            preset_count: MAX_PRESETS + 1,
        })
    );
    assert_eq!(
        validate_preset_slot_pure(MIN_PRESETS, MIN_PRESETS),
        Err(StudioBoundError::PresetIndexOutOfRange {
            preset_index: MIN_PRESETS,
            preset_count: MIN_PRESETS,
        })
    );
}

#[test]
fn scene_doc_rejects_extreme_non_finite_transforms_and_cycles() {
    let mut doc = EfSceneDoc::new("stage-1", "Stage One");
    let mut root = SceneNode::new("root", "Root", NodeKind::StageRoot);
    root.transform = Transform3D::identity();
    doc.nodes.push(root);
    assert!(validate_scene_doc(&doc).is_valid());
    let d1 = compute_scene_digest(&doc);
    let d2 = compute_scene_digest(&doc);
    assert_eq!(d1, d2);

    // Extreme non-finite transforms must fail validation cleanly.
    for bad_t in [
        Transform3D {
            translation: [f32::NAN, 0.0, 0.0],
            ..Transform3D::identity()
        },
        Transform3D {
            translation: [f32::INFINITY, 0.0, 0.0],
            ..Transform3D::identity()
        },
        Transform3D {
            rotation_xyzw: [1.0e25, 0.0, 0.0, 0.0],
            ..Transform3D::identity()
        },
        Transform3D {
            scale: [0.0, 1.0, 1.0],
            ..Transform3D::identity()
        },
        Transform3D {
            scale: [-1.0, 1.0, 1.0],
            ..Transform3D::identity()
        },
    ] {
        assert!(bad_t.validate().is_err());
    }

    let mut a = SceneNode::new("a", "A", NodeKind::TabletopProp);
    a.parent_id = Some("b".to_owned());
    let mut b = SceneNode::new("b", "B", NodeKind::TabletopProp);
    b.parent_id = Some("a".to_owned());
    doc.nodes.push(a);
    doc.nodes.push(b);
    let report = validate_scene_doc(&doc);
    assert!(!report.is_valid());
    assert!(report.issues.iter().any(|i| i.code == "parent_cycle"));
}
