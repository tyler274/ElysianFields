#![forbid(unsafe_code)]
//! Integration QA tests for `ef-scene-studio`.

use ef_scene_studio::{
    DEFAULT_CAMERA_FOV_DDEG, DEFAULT_PRESETS, DEFAULT_TIMELINE_MS, EfSceneDoc, EmittedAction,
    MAX_CAMERA_FOV_DDEG, MAX_PRESETS, MAX_TIMELINE_MS, MIN_CAMERA_FOV_DDEG, MIN_PRESETS,
    MIN_TIMELINE_MS, NodeKind, PropertyValue, SCENE_DOC_SCHEMA_VERSION, SceneEditCommand,
    SceneHistoryStack, SceneNode, SceneScriptGraph, SceneStudioError, ScriptEdge, ScriptEvalState,
    ScriptEvent, ScriptNode, ScriptNodeKind, StudioBoundError, Transform3D, VisibilityMode,
    apply_edit, clamp_camera_fov_ddeg_pure, clamp_preset_slot_pure, clamp_timeline_ms_pure,
    compute_scene_digest, evaluate_script_event, redo, undo, validate_camera_fov_ddeg_pure,
    validate_preset_slot_pure, validate_scene_doc, validate_script_graph,
    validate_timeline_ms_pure,
};

#[test]
fn timeline_camera_fov_and_preset_slot_exact_boundaries() {
    assert_eq!(clamp_timeline_ms_pure(MIN_TIMELINE_MS), MIN_TIMELINE_MS);
    assert_eq!(
        validate_timeline_ms_pure(MIN_TIMELINE_MS),
        Ok(MIN_TIMELINE_MS)
    );
    assert_eq!(
        validate_timeline_ms_pure(DEFAULT_TIMELINE_MS),
        Ok(DEFAULT_TIMELINE_MS)
    );
    assert_eq!(
        validate_timeline_ms_pure(MAX_TIMELINE_MS),
        Ok(MAX_TIMELINE_MS)
    );
    assert_eq!(
        validate_timeline_ms_pure(MAX_TIMELINE_MS + 1),
        Err(StudioBoundError::TimelineDurationExceeded {
            duration_ms: MAX_TIMELINE_MS + 1
        })
    );
    assert_eq!(clamp_timeline_ms_pure(u32::MAX), MAX_TIMELINE_MS);

    assert_eq!(
        clamp_camera_fov_ddeg_pure(MIN_CAMERA_FOV_DDEG - 1),
        MIN_CAMERA_FOV_DDEG
    );
    assert_eq!(
        validate_camera_fov_ddeg_pure(MIN_CAMERA_FOV_DDEG),
        Ok(MIN_CAMERA_FOV_DDEG)
    );
    assert_eq!(
        validate_camera_fov_ddeg_pure(DEFAULT_CAMERA_FOV_DDEG),
        Ok(DEFAULT_CAMERA_FOV_DDEG)
    );
    assert_eq!(
        validate_camera_fov_ddeg_pure(MAX_CAMERA_FOV_DDEG),
        Ok(MAX_CAMERA_FOV_DDEG)
    );
    assert_eq!(
        validate_camera_fov_ddeg_pure(MAX_CAMERA_FOV_DDEG + 1),
        Err(StudioBoundError::CameraFovOutOfRange {
            fov_ddeg: MAX_CAMERA_FOV_DDEG + 1
        })
    );
    assert_eq!(clamp_camera_fov_ddeg_pure(u16::MAX), MAX_CAMERA_FOV_DDEG);

    assert_eq!(clamp_preset_slot_pure(0, 0), 0);
    assert_eq!(
        clamp_preset_slot_pure(u16::MAX, MAX_PRESETS),
        MAX_PRESETS - 1
    );
    assert_eq!(validate_preset_slot_pure(0, MIN_PRESETS), Ok(0));
    assert_eq!(
        validate_preset_slot_pure(DEFAULT_PRESETS - 1, DEFAULT_PRESETS),
        Ok(DEFAULT_PRESETS - 1)
    );
    assert_eq!(
        validate_preset_slot_pure(MAX_PRESETS, MAX_PRESETS),
        Err(StudioBoundError::PresetIndexOutOfRange {
            preset_index: MAX_PRESETS,
            preset_count: MAX_PRESETS
        })
    );
    assert_eq!(
        validate_preset_slot_pure(0, 0),
        Err(StudioBoundError::InvalidPresetCount { preset_count: 0 })
    );
    assert_eq!(
        validate_preset_slot_pure(0, u16::MAX),
        Err(StudioBoundError::InvalidPresetCount {
            preset_count: u16::MAX
        })
    );

    let err_json = serde_json::to_string(&StudioBoundError::CameraFovOutOfRange { fov_ddeg: 999 })
        .expect("serialize bound err");
    assert!(err_json.is_ascii());
    let err_rt: StudioBoundError = serde_json::from_str(&err_json).expect("deserialize bound err");
    assert_eq!(
        err_rt,
        StudioBoundError::CameraFovOutOfRange { fov_ddeg: 999 }
    );
}

#[test]
fn scene_doc_validation_transform_parent_cycles_and_history_undo() {
    // Transform validation checks finiteness, positive scale, and unit quaternion norm.
    assert!(Transform3D::identity().validate().is_ok());
    let bad_transforms = [
        Transform3D {
            translation: [f32::NAN, 0.0, 0.0],
            ..Transform3D::identity()
        },
        Transform3D {
            scale: [1.0, 0.0, 1.0],
            ..Transform3D::identity()
        },
        Transform3D {
            scale: [1.0, -1.0, 1.0],
            ..Transform3D::identity()
        },
        Transform3D {
            rotation_xyzw: [0.0, 0.0, 0.0, 2.0],
            ..Transform3D::identity()
        },
    ];
    for t in bad_transforms {
        assert!(t.validate().is_err());
    }

    // Scene doc validator detects empty ids, duplicates, dangling parents, and 3-node cycles.
    let mut bad_doc = EfSceneDoc::new("  ", "Bad");
    let mut a = SceneNode::new("a", "A", NodeKind::StageRoot);
    a.parent_id = Some("c".to_owned());
    let mut b = SceneNode::new("b", "B", NodeKind::CameraRig);
    b.parent_id = Some("a".to_owned());
    let mut c = SceneNode::new("c", "C", NodeKind::LightFixture);
    c.parent_id = Some("b".to_owned());
    let mut d = SceneNode::new("d", "D", NodeKind::TabletopProp);
    d.parent_id = Some("missing".to_owned());
    bad_doc.nodes = vec![a, b, c, d];
    let report = validate_scene_doc(&bad_doc);
    assert!(!report.is_valid());
    let codes: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"empty_scene_id"));
    assert!(codes.contains(&"dangling_parent"));
    assert!(codes.contains(&"parent_cycle"));

    // History stack bounds, cycle/removal guards, and exact digest restoration on undo/redo.
    let mut doc = EfSceneDoc::new("qa-scene", "QA Scene");
    assert_eq!(doc.schema_version, SCENE_DOC_SCHEMA_VERSION);
    let mut history = SceneHistoryStack::default();
    assert_eq!(
        undo(&mut doc, &mut history),
        Err(SceneStudioError::NothingToUndo)
    );
    assert_eq!(
        redo(&mut doc, &mut history),
        Err(SceneStudioError::NothingToRedo)
    );

    let root = SceneNode::new("root", "Root", NodeKind::StageRoot);
    let mut child = SceneNode::new("child", "Child", NodeKind::CameraRig);
    child.parent_id = Some("root".to_owned());

    let d0 = compute_scene_digest(&doc);
    let _ = apply_edit(
        &mut doc,
        &mut history,
        SceneEditCommand::AddNode {
            node: root,
            index: None,
        },
    )
    .expect("add root");
    let _ = apply_edit(
        &mut doc,
        &mut history,
        SceneEditCommand::AddNode {
            node: child,
            index: None,
        },
    )
    .expect("add child");
    assert!(matches!(
        apply_edit(
            &mut doc,
            &mut history,
            SceneEditCommand::RemoveNode {
                node_id: "root".to_owned()
            }
        ),
        Err(SceneStudioError::InvalidEdit { .. })
    ));
    assert!(matches!(
        apply_edit(
            &mut doc,
            &mut history,
            SceneEditCommand::ReparentNode {
                node_id: "root".to_owned(),
                parent_id: Some("child".to_owned())
            }
        ),
        Err(SceneStudioError::ParentCycle { .. })
    ));

    let d_with_nodes = compute_scene_digest(&doc);
    let _ = undo(&mut doc, &mut history).expect("undo child");
    let _ = undo(&mut doc, &mut history).expect("undo root");
    assert_eq!(compute_scene_digest(&doc), d0);
    let _ = redo(&mut doc, &mut history).expect("redo root");
    let _ = redo(&mut doc, &mut history).expect("redo child");
    assert_eq!(compute_scene_digest(&doc), d_with_nodes);

    // Zero max_depth history never retains undo entries.
    let mut zero_hist = SceneHistoryStack::new(0);
    let _ = apply_edit(
        &mut doc,
        &mut zero_hist,
        SceneEditCommand::SetVisibility {
            node_id: "child".to_owned(),
            visibility: VisibilityMode::EditorOnly,
        },
    )
    .expect("apply with zero history");
    assert_eq!(zero_hist.undo_len(), 0);
    assert!(SceneStudioError::NothingToUndo.to_string().is_ascii());
}

#[test]
fn script_graph_validation_eval_determinism_and_scene_digest() {
    // Cycle and type mismatch caught by validate_script_graph.
    let mut bad_graph = SceneScriptGraph::new("bad-graph");
    bad_graph.nodes = vec![
        ScriptNode::with_default_ports(
            "n1",
            "Enter",
            ScriptNodeKind::OnTriggerEnter {
                trigger_id: "t1".to_owned(),
            },
        ),
        ScriptNode::with_default_ports("n2", "Branch", ScriptNodeKind::BranchBool),
        ScriptNode::with_default_ports(
            "n3",
            "Cue",
            ScriptNodeKind::EmitStageCue {
                cue_id: "cue-1".to_owned(),
            },
        ),
    ];
    bad_graph.edges = vec![
        ScriptEdge::new("n1", "trigger_id", "n2", "condition"), // Text -> Bool mismatch
        ScriptEdge::new("n2", "true", "n3", "exec"),
        ScriptEdge::new("n3", "exec", "n2", "exec"), // Cycle
    ];
    let bad_report = validate_script_graph(&bad_graph);
    assert!(!bad_report.is_valid());
    let codes: Vec<&str> = bad_report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"port_type_mismatch"));
    assert!(codes.contains(&"cycle_detected"));

    // Valid graph evaluates deterministically and respects max_steps budget.
    let mut graph = SceneScriptGraph::new("qa-graph");
    graph.nodes = vec![
        ScriptNode::with_default_ports("enter", "Scene Enter", ScriptNodeKind::OnSceneEnter),
        ScriptNode::with_default_ports(
            "flag",
            "Set Ready",
            ScriptNodeKind::SetFlag {
                flag: "ready".to_owned(),
                value: true,
            },
        ),
        ScriptNode::with_default_ports(
            "cue",
            "Stage Cue",
            ScriptNodeKind::EmitStageCue {
                cue_id: "intro-lights".to_owned(),
            },
        ),
    ];
    graph.edges = vec![
        ScriptEdge::new("enter", "exec", "flag", "exec"),
        ScriptEdge::new("flag", "exec", "cue", "exec"),
    ];
    let mut state_a = ScriptEvalState::default();
    let mut state_b = ScriptEvalState::default();
    let out_a =
        evaluate_script_event(&graph, &ScriptEvent::SceneEnter, &mut state_a).expect("eval a");
    let out_b =
        evaluate_script_event(&graph, &ScriptEvent::SceneEnter, &mut state_b).expect("eval b");
    assert_eq!(out_a, out_b);
    assert_eq!(
        out_a,
        vec![
            EmittedAction::SetFlag {
                flag: "ready".to_owned(),
                value: true
            },
            EmittedAction::StageCue {
                cue_id: "intro-lights".to_owned()
            }
        ]
    );

    let mut tight_state = ScriptEvalState {
        max_steps: 1,
        ..ScriptEvalState::default()
    };
    assert_eq!(
        evaluate_script_event(&graph, &ScriptEvent::SceneEnter, &mut tight_state),
        Err(SceneStudioError::StepBudgetExceeded { max_steps: 1 })
    );

    // Scene doc digest sensitivity and pure-ASCII JSON round-trip.
    let mut doc = EfSceneDoc::new("det-scene", "Deterministic Scene");
    let mut node = SceneNode::new("cam", "Main Cam", NodeKind::CameraRig);
    let _ = node
        .properties
        .insert("preset_slot".to_owned(), PropertyValue::Int(0));
    doc.nodes.push(node);
    doc.script_graph = Some(graph);
    assert!(validate_scene_doc(&doc).is_valid());

    let d1 = compute_scene_digest(&doc);
    let d2 = compute_scene_digest(&doc);
    assert_eq!(d1, d2);
    let json = serde_json::to_string(&doc).expect("serialize doc");
    assert!(json.is_ascii());
    let decoded: EfSceneDoc = serde_json::from_str(&json).expect("deserialize doc");
    assert_eq!(decoded, doc);
    assert_eq!(compute_scene_digest(&decoded), d1);

    let mut mutated = doc;
    mutated.title = "Mutated Scene".to_owned();
    assert_ne!(compute_scene_digest(&mutated), d1);
}
