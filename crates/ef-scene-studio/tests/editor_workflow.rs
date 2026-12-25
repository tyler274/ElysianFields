//! Integration tests for the Scene Studio editor workflow (`gizmo`, `inspector`, `hot_reload`).

use ef_scene_studio::{
    AssetFileSnapshot, EfSceneDoc, EntityInspectorSnapshot, GizmoAxis, GizmoDragInput,
    GizmoDragResult, GizmoMode, HotReloadEvent, HotReloadEventKind, HotReloadTracker,
    MIN_GIZMO_SCALE, NodeKind, PropertyValue, QUAT_NORM_EPSILON, SceneEditCommand,
    SceneHistoryStack, SceneNode, SceneStudioError, SnapMode, SnapSettings, Transform3D,
    VisibilityMode, apply_edit, compute_gizmo_edit, compute_scene_digest, inspect_scene_hierarchy,
    reconcile_asset_snapshots, redo, undo,
};

fn make_editor_scene() -> EfSceneDoc {
    let mut doc = EfSceneDoc::new("stage-editor-01", "Editor Test Stage");

    // Deliberately insert nodes in unsorted order to exercise deterministic DFS sorting.
    let mut vfx = SceneNode::new("vfx_spark", "Spark VFX", NodeKind::VfxAnchor);
    vfx.parent_id = Some("table".to_owned());

    let mut actor_b = SceneNode::new("actor_beta", "Beta Actor", NodeKind::CharacterActor);
    actor_b.parent_id = Some("root".to_owned());
    actor_b.asset_ref = Some("actors/shared.vrm".to_owned());

    let mut table = SceneNode::new("table", "Main Table", NodeKind::TabletopProp);
    table.parent_id = Some("root".to_owned());
    table.asset_ref = Some("props/table.glb".to_owned());
    table.transform = Transform3D {
        translation: [1.0, 0.5, -0.5],
        rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };

    let mut actor_a = SceneNode::new("actor_alpha", "Alpha Actor", NodeKind::CharacterActor);
    actor_a.parent_id = Some("root".to_owned());
    actor_a.asset_ref = Some("actors/shared.vrm".to_owned());
    actor_a.tags = vec!["hero".to_owned(), "playable".to_owned()];
    actor_a.visibility = VisibilityMode::EditorOnly;
    actor_a
        .properties
        .insert("active".to_owned(), PropertyValue::Bool(true));
    actor_a
        .properties
        .insert("label".to_owned(), PropertyValue::Text("Lead".to_owned()));
    actor_a
        .properties
        .insert("offset".to_owned(), PropertyValue::Vec3([0.0, 1.0, 2.0]));
    actor_a
        .properties
        .insert("seat".to_owned(), PropertyValue::Int(2));
    actor_a.properties.insert(
        "tint".to_owned(),
        PropertyValue::ColorRgba([1.0, 0.5, 0.25, 1.0]),
    );
    actor_a
        .properties
        .insert("weight".to_owned(), PropertyValue::Float(1.5));

    let root = SceneNode::new("root", "Stage Root", NodeKind::StageRoot);

    doc.nodes = vec![vfx, actor_b, table, actor_a, root];
    doc
}

#[test]
fn gizmo_snapped_translate_rotate_scale_undo_redo_restore_exact_digest() {
    let mut doc = make_editor_scene();
    let mut history = SceneHistoryStack::default();
    let d0 = compute_scene_digest(&doc);

    let snap = SnapSettings {
        translate_step: 0.5,
        rotate_step_deg: 45.0,
        scale_step: 0.25,
        mode: SnapMode::Grid,
    };

    // Translate XZ: 0.73 snaps to 0.5.
    let translate_res = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "table".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::XZ,
            delta: 0.73,
            snap,
        },
    )
    .expect("translate gizmo should succeed");
    assert_eq!(translate_res.after.translation, [1.5, 0.5, 0.0]);
    assert!(matches!(
        translate_res.command,
        SceneEditCommand::SetTransform { .. }
    ));

    let o1 = apply_edit(&mut doc, &mut history, translate_res.command).expect("apply translate");
    let d1 = o1.digest_after;
    assert_ne!(d1, d0);

    // Rotate Y: 88.0 deg snaps to 90.0 deg with unit quaternion norm.
    let rotate_res = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "table".to_owned(),
            mode: GizmoMode::Rotate,
            axis: GizmoAxis::Y,
            delta: 88.0,
            snap,
        },
    )
    .expect("rotate gizmo should succeed");
    let q = rotate_res.after.rotation_xyzw;
    let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    assert!((norm - 1.0).abs() < QUAT_NORM_EPSILON, "norm={norm}");
    assert!((q[1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);
    assert!((q[3] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-5);

    let o2 = apply_edit(&mut doc, &mut history, rotate_res.command).expect("apply rotate");
    let d2 = o2.digest_after;

    // Scale Uniform negative drag clamps strictly to MIN_GIZMO_SCALE (>= 1e-4).
    let scale_res = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "table".to_owned(),
            mode: GizmoMode::Scale,
            axis: GizmoAxis::Uniform,
            delta: -5.0,
            snap,
        },
    )
    .expect("scale gizmo should succeed");
    assert_eq!(scale_res.after.scale, [MIN_GIZMO_SCALE; 3]);
    assert!(scale_res.after.scale.iter().all(|v| *v >= 1e-4));

    let o3 = apply_edit(&mut doc, &mut history, scale_res.command).expect("apply scale");
    let d3 = o3.digest_after;

    // Undo all three steps and confirm exact digest restoration.
    assert_eq!(
        undo(&mut doc, &mut history).expect("undo 3").digest_after,
        d2
    );
    assert_eq!(
        undo(&mut doc, &mut history).expect("undo 2").digest_after,
        d1
    );
    assert_eq!(
        undo(&mut doc, &mut history).expect("undo 1").digest_after,
        d0
    );
    assert_eq!(compute_scene_digest(&doc), d0);

    // Redo forward and confirm exact digest restoration.
    assert_eq!(
        redo(&mut doc, &mut history).expect("redo 1").digest_after,
        d1
    );
    assert_eq!(
        redo(&mut doc, &mut history).expect("redo 2").digest_after,
        d2
    );
    assert_eq!(
        redo(&mut doc, &mut history).expect("redo 3").digest_after,
        d3
    );
    assert_eq!(compute_scene_digest(&doc), d3);
}

#[test]
fn gizmo_disabled_snap_and_plane_axis_rotation() {
    let doc = make_editor_scene();
    let unsnapped = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "table".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::XY,
            delta: 0.37,
            snap: SnapSettings {
                mode: SnapMode::Disabled,
                ..SnapSettings::default()
            },
        },
    )
    .expect("unsnapped translate");
    assert!((unsnapped.after.translation[0] - 1.37).abs() < 1e-5);
    assert!((unsnapped.after.translation[1] - 0.87).abs() < 1e-5);
    assert_eq!(unsnapped.after.translation[2], -0.5);

    let rot_uniform = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "table".to_owned(),
            mode: GizmoMode::Rotate,
            axis: GizmoAxis::Uniform,
            delta: 60.0,
            snap: SnapSettings::default(),
        },
    )
    .expect("uniform axis rotation");
    let q = rot_uniform.after.rotation_xyzw;
    let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    assert!((norm - 1.0).abs() < 1e-5);
}

#[test]
fn gizmo_rejects_missing_nodes_and_non_finite_deltas() {
    let doc = make_editor_scene();

    let missing = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "does_not_exist".to_owned(),
            mode: GizmoMode::Translate,
            axis: GizmoAxis::X,
            delta: 1.0,
            snap: SnapSettings::default(),
        },
    );
    assert_eq!(
        missing,
        Err(SceneStudioError::NodeNotFound {
            node_id: "does_not_exist".to_owned()
        })
    );

    for bad_delta in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let err = compute_gizmo_edit(
            &doc,
            &GizmoDragInput {
                node_id: "table".to_owned(),
                mode: GizmoMode::Rotate,
                axis: GizmoAxis::Z,
                delta: bad_delta,
                snap: SnapSettings::default(),
            },
        );
        assert!(
            matches!(err, Err(SceneStudioError::InvalidTransform { .. })),
            "expected InvalidTransform for delta={bad_delta}, got {err:?}"
        );
    }

    let bad_snap = compute_gizmo_edit(
        &doc,
        &GizmoDragInput {
            node_id: "table".to_owned(),
            mode: GizmoMode::Scale,
            axis: GizmoAxis::Y,
            delta: 1.0,
            snap: SnapSettings {
                scale_step: -0.5,
                mode: SnapMode::Grid,
                ..SnapSettings::default()
            },
        },
    );
    assert!(matches!(
        bad_snap,
        Err(SceneStudioError::InvalidTransform { .. })
    ));
}

#[test]
fn inspector_returns_deterministic_dfs_hierarchy_detail_and_validation() {
    let doc = make_editor_scene();
    let expected_digest = compute_scene_digest(&doc);

    let snap = inspect_scene_hierarchy(&doc, Some("actor_alpha"));
    assert_eq!(snap.scene_id, "stage-editor-01");
    assert_eq!(snap.title, "Editor Test Stage");
    assert_eq!(snap.node_count, 5);
    assert_eq!(snap.scene_digest, expected_digest);
    assert!(snap.validation.is_valid());

    let order: Vec<(&str, usize)> = snap
        .hierarchy
        .iter()
        .map(|row| (row.node_id.as_str(), row.depth))
        .collect();
    assert_eq!(
        order,
        vec![
            ("root", 0),
            ("actor_alpha", 1),
            ("actor_beta", 1),
            ("table", 1),
            ("vfx_spark", 2),
        ]
    );

    let detail = snap.selected.expect("selected node detail should exist");
    assert_eq!(detail.id, "actor_alpha");
    assert_eq!(detail.visibility, VisibilityMode::EditorOnly);
    assert_eq!(detail.tags, vec!["hero", "playable"]);
    let prop_summary: Vec<(&str, &str, &str)> = detail
        .properties
        .iter()
        .map(|p| {
            (
                p.key.as_str(),
                p.value_type.as_str(),
                p.display_value.as_str(),
            )
        })
        .collect();
    assert_eq!(
        prop_summary,
        vec![
            ("active", "bool", "true"),
            ("label", "text", "Lead"),
            ("offset", "vec3", "[0, 1, 2]"),
            ("seat", "int", "2"),
            ("tint", "color_rgba", "rgba(1, 0.5, 0.25, 1)"),
            ("weight", "float", "1.5"),
        ]
    );

    // Unknown selection yields None without failing.
    let missing_sel = inspect_scene_hierarchy(&doc, Some("missing"));
    assert!(missing_sel.selected.is_none());

    // Invalid document with a pure parent cycle still reports every node and diagnostics.
    let mut broken = EfSceneDoc::new("broken-inspector", "Broken");
    let mut cyc_a = SceneNode::new("cyc_a", "Cycle A", NodeKind::StageRoot);
    cyc_a.parent_id = Some("cyc_b".to_owned());
    let mut cyc_b = SceneNode::new("cyc_b", "Cycle B", NodeKind::StageRoot);
    cyc_b.parent_id = Some("cyc_a".to_owned());
    let mut orphan = SceneNode::new("orphan", "Orphan", NodeKind::VfxAnchor);
    orphan.parent_id = Some("ghost".to_owned());
    broken.nodes = vec![cyc_b, cyc_a, orphan];

    let broken_snap = inspect_scene_hierarchy(&broken, None);
    assert!(!broken_snap.validation.is_valid());
    let broken_ids: Vec<&str> = broken_snap
        .hierarchy
        .iter()
        .map(|row| row.node_id.as_str())
        .collect();
    assert_eq!(broken_ids, vec!["orphan", "cyc_a", "cyc_b"]);
}

#[test]
fn hot_reload_tracks_add_modify_remove_and_noop_stability() {
    let doc = make_editor_scene();
    let mut tracker = HotReloadTracker::new();
    assert_eq!(tracker.revision, 0);

    // Empty against empty is a no-op.
    assert!(reconcile_asset_snapshots(&mut tracker, &doc, &[]).is_empty());
    assert_eq!(tracker.revision, 0);

    // Added (deliberately unsorted input slice).
    let initial = vec![
        AssetFileSnapshot {
            logical_path: "props/table.glb".to_owned(),
            content_hash_fnv1a: 0x1111,
            size_bytes: 1024,
        },
        AssetFileSnapshot {
            logical_path: "actors/shared.vrm".to_owned(),
            content_hash_fnv1a: 0x2222,
            size_bytes: 4096,
        },
        AssetFileSnapshot {
            logical_path: "unused/sky.hdr".to_owned(),
            content_hash_fnv1a: 0x3333,
            size_bytes: 2048,
        },
    ];
    let added = reconcile_asset_snapshots(&mut tracker, &doc, &initial);
    assert_eq!(tracker.revision, 1);
    assert_eq!(added.len(), 3);
    assert_eq!(added[0].logical_path, "actors/shared.vrm");
    assert_eq!(added[0].kind, HotReloadEventKind::Added);
    assert_eq!(
        added[0].affected_node_ids,
        vec!["actor_alpha".to_owned(), "actor_beta".to_owned()]
    );
    assert_eq!(added[0].new_hash, Some(0x2222));
    assert_eq!(added[0].revision, 1);

    assert_eq!(added[1].logical_path, "props/table.glb");
    assert_eq!(added[1].affected_node_ids, vec!["table".to_owned()]);

    assert_eq!(added[2].logical_path, "unused/sky.hdr");
    assert!(added[2].affected_node_ids.is_empty());

    // Identical snapshots in different order emit nothing and leave revision unchanged.
    let reordered = vec![initial[2].clone(), initial[0].clone(), initial[1].clone()];
    assert!(reconcile_asset_snapshots(&mut tracker, &doc, &reordered).is_empty());
    assert_eq!(tracker.revision, 1);

    // Modify shared.vrm (hash change), modify sky.hdr (size-only change), remove table.glb.
    let updated = vec![
        AssetFileSnapshot {
            logical_path: "actors/shared.vrm".to_owned(),
            content_hash_fnv1a: 0x9999,
            size_bytes: 4096,
        },
        AssetFileSnapshot {
            logical_path: "unused/sky.hdr".to_owned(),
            content_hash_fnv1a: 0x3333,
            size_bytes: 2096,
        },
    ];
    let diff = reconcile_asset_snapshots(&mut tracker, &doc, &updated);
    assert_eq!(tracker.revision, 2);
    assert_eq!(diff.len(), 3);
    assert_eq!(
        diff[0],
        HotReloadEvent {
            logical_path: "actors/shared.vrm".to_owned(),
            kind: HotReloadEventKind::Modified,
            affected_node_ids: vec!["actor_alpha".to_owned(), "actor_beta".to_owned()],
            revision: 2,
            new_hash: Some(0x9999),
        }
    );
    assert_eq!(
        diff[1],
        HotReloadEvent {
            logical_path: "props/table.glb".to_owned(),
            kind: HotReloadEventKind::Removed,
            affected_node_ids: vec!["table".to_owned()],
            revision: 2,
            new_hash: None,
        }
    );
    assert_eq!(
        diff[2],
        HotReloadEvent {
            logical_path: "unused/sky.hdr".to_owned(),
            kind: HotReloadEventKind::Modified,
            affected_node_ids: Vec::new(),
            revision: 2,
            new_hash: Some(0x3333),
        }
    );

    // Repeating updated snapshots is again a no-op.
    assert!(reconcile_asset_snapshots(&mut tracker, &doc, &updated).is_empty());
    assert_eq!(tracker.revision, 2);
}

#[test]
fn editor_workflow_types_round_trip_serde_json() {
    let doc = make_editor_scene();

    let drag_input = GizmoDragInput {
        node_id: "table".to_owned(),
        mode: GizmoMode::Translate,
        axis: GizmoAxis::YZ,
        delta: 1.25,
        snap: SnapSettings {
            translate_step: 0.25,
            rotate_step_deg: 15.0,
            scale_step: 0.1,
            mode: SnapMode::Grid,
        },
    };
    let input_decoded: GizmoDragInput =
        serde_json::from_str(&serde_json::to_string(&drag_input).expect("ser input"))
            .expect("de input");
    assert_eq!(input_decoded, drag_input);

    let drag_result = compute_gizmo_edit(&doc, &drag_input).expect("gizmo edit");
    let result_decoded: GizmoDragResult =
        serde_json::from_str(&serde_json::to_string(&drag_result).expect("ser result"))
            .expect("de result");
    assert_eq!(result_decoded, drag_result);

    let inspector = inspect_scene_hierarchy(&doc, Some("actor_alpha"));
    let inspector_decoded: EntityInspectorSnapshot =
        serde_json::from_str(&serde_json::to_string(&inspector).expect("ser inspector"))
            .expect("de inspector");
    assert_eq!(inspector_decoded, inspector);

    let mut tracker = HotReloadTracker::new();
    let events = reconcile_asset_snapshots(
        &mut tracker,
        &doc,
        &[AssetFileSnapshot {
            logical_path: "props/table.glb".to_owned(),
            content_hash_fnv1a: 0xABCD,
            size_bytes: 512,
        }],
    );
    let tracker_decoded: HotReloadTracker =
        serde_json::from_str(&serde_json::to_string(&tracker).expect("ser tracker"))
            .expect("de tracker");
    let events_decoded: Vec<HotReloadEvent> =
        serde_json::from_str(&serde_json::to_string(&events).expect("ser events"))
            .expect("de events");
    assert_eq!(tracker_decoded, tracker);
    assert_eq!(events_decoded, events);
}
