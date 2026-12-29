//! G141 integration QA tests for `ef-scene-studio` covering scene hierarchy
//! validation edge cases, gizmo non-finite/scale clamping, hot-reload tracker
//! determinism, and digest stability.

#![forbid(unsafe_code)]

use ef_scene_studio::{
    AssetFileSnapshot, EfSceneDoc, GizmoAxis, GizmoDragInput, GizmoMode, HotReloadEventKind,
    HotReloadTracker, MIN_GIZMO_SCALE, NodeKind, QUAT_NORM_EPSILON, SceneNode, SceneStudioError,
    SnapSettings, Transform3D, compute_gizmo_edit, compute_scene_digest, reconcile_asset_snapshots,
    validate_scene_doc,
};

#[test]
fn scene_doc_self_parent_duplicate_empty_id_and_quat_epsilon_bounds() {
    let mut doc = EfSceneDoc::new("qa-edge", "Edge Cases");
    let mut self_node = SceneNode::new("self_n", "Self", NodeKind::StageRoot);
    self_node.parent_id = Some("self_n".to_owned());

    let dup_a = SceneNode::new("dup", "Dup A", NodeKind::TabletopProp);
    let dup_b = SceneNode::new("dup", "Dup B", NodeKind::TabletopProp);
    let empty_n = SceneNode::new("   ", "Empty", NodeKind::VfxAnchor);

    doc.nodes = vec![self_node, dup_a, dup_b, empty_n];
    let report = validate_scene_doc(&doc);
    assert!(!report.is_valid());
    let codes: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"parent_cycle"));
    assert!(codes.contains(&"duplicate_node_id"));
    assert!(codes.contains(&"empty_node_id"));

    let within_eps = Transform3D {
        rotation_xyzw: [0.0, 0.0, 0.0, 1.0 + QUAT_NORM_EPSILON * 0.5],
        ..Transform3D::identity()
    };
    assert!(within_eps.validate().is_ok());

    let outside_eps = Transform3D {
        rotation_xyzw: [0.0, 0.0, 0.0, 1.0 + QUAT_NORM_EPSILON * 2.0],
        ..Transform3D::identity()
    };
    assert!(outside_eps.validate().is_err());

    let nan_scale = Transform3D {
        scale: [1.0, f32::NAN, 1.0],
        ..Transform3D::identity()
    };
    assert!(nan_scale.validate().is_err());
}

#[test]
fn gizmo_rejects_non_finite_delta_and_clamps_scale_above_floor() {
    let mut doc = EfSceneDoc::new("qa-gizmo", "Gizmo QA");
    doc.nodes
        .push(SceneNode::new("prop", "Prop", NodeKind::TabletopProp));

    assert!(matches!(
        compute_gizmo_edit(
            &doc,
            &GizmoDragInput {
                node_id: "missing".to_owned(),
                mode: GizmoMode::Translate,
                axis: GizmoAxis::X,
                delta: 1.0,
                snap: SnapSettings::default(),
            }
        ),
        Err(SceneStudioError::NodeNotFound { .. })
    ));

    for bad_delta in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(
            compute_gizmo_edit(
                &doc,
                &GizmoDragInput {
                    node_id: "prop".to_owned(),
                    mode: GizmoMode::Translate,
                    axis: GizmoAxis::X,
                    delta: bad_delta,
                    snap: SnapSettings::default(),
                }
            ),
            Err(SceneStudioError::InvalidTransform { .. })
        ));
    }

    let shrink = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "prop".to_owned(),
            mode: GizmoMode::Scale,
            axis: GizmoAxis::Uniform,
            delta: -10.0,
            snap: SnapSettings::default(),
        },
    )
    .expect("uniform shrink clamps");
    assert!(shrink.after.validate().is_ok());
    assert!(shrink.after.scale.iter().all(|&s| s >= MIN_GIZMO_SCALE));
}

#[test]
fn hot_reload_reconciliation_revision_monotonicity_and_digest_determinism() {
    let mut doc = EfSceneDoc::new("qa-reload", "Reload QA");
    let mut n1 = SceneNode::new("n_a", "A", NodeKind::CharacterActor);
    n1.asset_ref = Some("meshes/a.glb".to_owned());
    let mut n2 = SceneNode::new("n_b", "B", NodeKind::CharacterActor);
    n2.asset_ref = Some("meshes/a.glb".to_owned());
    doc.nodes = vec![n2, n1];

    let mut tracker = HotReloadTracker::new();
    let snap_v1 = [AssetFileSnapshot {
        logical_path: "meshes/a.glb".to_owned(),
        content_hash_fnv1a: 0x1111,
        size_bytes: 1024,
    }];
    let added = reconcile_asset_snapshots(&mut tracker, &doc, &snap_v1);
    assert_eq!(tracker.revision, 1);
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].kind, HotReloadEventKind::Added);
    assert_eq!(added[0].affected_node_ids, vec!["n_a", "n_b"]);

    // No-op reconciliation must not bump revision.
    let noop = reconcile_asset_snapshots(&mut tracker, &doc, &snap_v1);
    assert!(noop.is_empty());
    assert_eq!(tracker.revision, 1);

    let snap_v2 = [AssetFileSnapshot {
        logical_path: "meshes/a.glb".to_owned(),
        content_hash_fnv1a: 0x2222,
        size_bytes: 1024,
    }];
    let modified = reconcile_asset_snapshots(&mut tracker, &doc, &snap_v2);
    assert_eq!(tracker.revision, 2);
    assert_eq!(modified[0].kind, HotReloadEventKind::Modified);

    let removed = reconcile_asset_snapshots(&mut tracker, &doc, &[]);
    assert_eq!(tracker.revision, 3);
    assert_eq!(removed[0].kind, HotReloadEventKind::Removed);
    assert_eq!(removed[0].new_hash, None);

    assert_eq!(compute_scene_digest(&doc), compute_scene_digest(&doc));
}
