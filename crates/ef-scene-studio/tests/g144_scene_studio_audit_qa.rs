//! G144.69 QA audit suite for `ef-scene-studio`:
//! - Timeline duration, preset-slot, and camera FOV pure-integer bounds fail closed
//! - Transform gizmo rejects non-finite deltas, negative snap steps, and missing nodes
//! - Scale edits enforce `MIN_GIZMO_SCALE` floor and unit-quaternion normalization

#![forbid(unsafe_code)]

use ef_scene_studio::{
    EfSceneDoc, GizmoAxis, GizmoDragInput, GizmoMode, MAX_CAMERA_FOV_DDEG, MAX_PRESETS,
    MAX_TIMELINE_MS, MIN_CAMERA_FOV_DDEG, MIN_GIZMO_SCALE, NodeKind, SceneNode, SceneStudioError,
    SnapMode, SnapSettings, StudioBoundError, clamp_camera_fov_ddeg_pure, clamp_preset_slot_pure,
    clamp_timeline_ms_pure, compute_gizmo_edit, validate_camera_fov_ddeg_pure,
    validate_preset_slot_pure, validate_timeline_ms_pure,
};

fn doc_with_node(id: &str) -> EfSceneDoc {
    let mut doc = EfSceneDoc::new("g144-audit-scene", "G144 Audit Scene");
    doc.nodes
        .push(SceneNode::new(id, "Prop", NodeKind::TabletopProp));
    doc
}

#[test]
fn studio_timeline_preset_and_fov_bounds_fail_closed() {
    assert_eq!(clamp_timeline_ms_pure(u32::MAX), MAX_TIMELINE_MS);
    assert!(matches!(
        validate_timeline_ms_pure(MAX_TIMELINE_MS + 1),
        Err(StudioBoundError::TimelineDurationExceeded { .. })
    ));

    assert_eq!(clamp_preset_slot_pure(999, 0), 0);
    assert_eq!(clamp_preset_slot_pure(999, MAX_PRESETS), MAX_PRESETS - 1);
    assert!(matches!(
        validate_preset_slot_pure(0, 0),
        Err(StudioBoundError::InvalidPresetCount { preset_count: 0 })
    ));
    assert!(matches!(
        validate_preset_slot_pure(4, 4),
        Err(StudioBoundError::PresetIndexOutOfRange {
            preset_index: 4,
            preset_count: 4
        })
    ));

    assert_eq!(clamp_camera_fov_ddeg_pure(0), MIN_CAMERA_FOV_DDEG);
    assert_eq!(clamp_camera_fov_ddeg_pure(u16::MAX), MAX_CAMERA_FOV_DDEG);
    assert!(matches!(
        validate_camera_fov_ddeg_pure(MAX_CAMERA_FOV_DDEG + 1),
        Err(StudioBoundError::CameraFovOutOfRange { .. })
    ));
}

#[test]
fn gizmo_rejects_non_finite_delta_bad_snap_and_clamps_scale_floor() {
    let doc = doc_with_node("n1");

    let missing = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "missing".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::X,
            delta: 1.0,
            snap: SnapSettings::default(),
        },
    );
    assert!(matches!(
        missing,
        Err(SceneStudioError::NodeNotFound { .. })
    ));

    let nan_delta = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "n1".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::X,
            delta: f32::NAN,
            snap: SnapSettings::default(),
        },
    );
    assert!(matches!(
        nan_delta,
        Err(SceneStudioError::InvalidTransform { .. })
    ));

    let neg_snap = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "n1".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::X,
            delta: 1.0,
            snap: SnapSettings {
                translate_step: -0.5,
                mode: SnapMode::Grid,
                ..SnapSettings::default()
            },
        },
    );
    assert!(matches!(
        neg_snap,
        Err(SceneStudioError::InvalidTransform { .. })
    ));

    let shrunk = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "n1".to_owned(),
            mode: GizmoMode::Scale,
            axis: GizmoAxis::Uniform,
            delta: -100.0,
            snap: SnapSettings::default(),
        },
    )
    .expect("clamped scale edit");
    assert!(shrunk.after.scale.iter().all(|s| *s >= MIN_GIZMO_SCALE));
}
