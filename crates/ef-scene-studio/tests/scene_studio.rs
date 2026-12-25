//! Integration tests for `ef-scene-studio`.

use bevy::MinimalPlugins;
use bevy::prelude::App;
use bevy::state::app::StatesPlugin;
use ef_scene_studio::{
    ActiveSceneDoc, ActiveSceneHistory, CompareOp, EfSceneDoc, EmittedAction, NodeKind,
    PendingScriptEvent, PortType, PropertyValue, SCENE_DOC_SCHEMA_VERSION, SceneEditCommand,
    SceneHistoryStack, SceneNode, SceneScriptGraph, SceneScriptRuntime, SceneStudioError,
    SceneStudioPlugin, ScriptEdge, ScriptEvalState, ScriptEvent, ScriptNode, ScriptNodeKind,
    ScriptPort, Transform3D, VisibilityMode, apply_edit, build_headless_scene_studio_app,
    compute_scene_digest, evaluate_script_event, redo, undo, validate_scene_doc,
    validate_script_graph,
};

fn make_stage_scene() -> EfSceneDoc {
    let mut doc = EfSceneDoc::new("stage-astrum-01", "Astrum Chamber");

    let root = SceneNode::new("root", "Stage Root", NodeKind::StageRoot);
    let mut table = SceneNode::new("table", "Main Tabletop", NodeKind::TabletopProp);
    table.parent_id = Some("root".to_owned());
    table.transform = Transform3D {
        translation: [0.0, 0.75, 0.0],
        rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };

    let mut actor = SceneNode::new("actor_lead", "Lead Actor", NodeKind::CharacterActor);
    actor.parent_id = Some("root".to_owned());
    actor.asset_ref = Some("actors/lead.vrm".to_owned());
    actor.tags = vec!["actor".to_owned(), "primary".to_owned()];
    actor
        .properties
        .insert("seat".to_owned(), PropertyValue::Int(1));

    let mut cam = SceneNode::new("cam_main", "Hero Camera", NodeKind::CameraRig);
    cam.parent_id = Some("root".to_owned());

    let mut key_light = SceneNode::new("light_key", "Key Light", NodeKind::LightFixture);
    key_light.parent_id = Some("root".to_owned());
    key_light.properties.insert(
        "color".to_owned(),
        PropertyValue::ColorRgba([1.0, 0.95, 0.9, 1.0]),
    );

    let mut vfx = SceneNode::new("vfx_center", "Center VFX Anchor", NodeKind::VfxAnchor);
    vfx.parent_id = Some("table".to_owned());

    let mut audio = SceneNode::new("audio_bgm", "Stage Audio", NodeKind::AudioEmitter);
    audio.parent_id = Some("root".to_owned());

    let mut trigger = SceneNode::new("trig_boss", "Boss Trigger", NodeKind::TriggerVolume);
    trigger.parent_id = Some("root".to_owned());
    trigger.visibility = VisibilityMode::EditorOnly;

    doc.nodes = vec![root, table, actor, cam, key_light, vfx, audio, trigger];
    doc
}

fn make_boss_phase_graph() -> SceneScriptGraph {
    let mut graph = SceneScriptGraph::new("boss-phase-graph");
    graph.nodes = vec![
        ScriptNode::with_default_ports(
            "n_phase2",
            "On Boss Phase 2",
            ScriptNodeKind::OnBossPhase { phase: 2 },
        ),
        ScriptNode::with_default_ports(
            "n_cmp",
            "Phase >= 2",
            ScriptNodeKind::CompareInt {
                op: CompareOp::Ge,
                rhs: 2,
            },
        ),
        ScriptNode::with_default_ports(
            "n_audio",
            "Boss Theme Cue",
            ScriptNodeKind::PlayAudioCue {
                cue_id: "cue_boss_phase2_theme".to_owned(),
            },
        ),
        ScriptNode::with_default_ports(
            "n_vfx",
            "Summon Burst",
            ScriptNodeKind::SpawnVfxCue {
                cue_id: "vfx_phase2_burst".to_owned(),
                anchor_id: Some("vfx_center".to_owned()),
            },
        ),
        ScriptNode::with_default_ports(
            "n_flag",
            "Mark Enraged",
            ScriptNodeKind::SetFlag {
                flag: "boss_enraged".to_owned(),
                value: true,
            },
        ),
        ScriptNode::with_default_ports(
            "n_low_audio",
            "Calm Theme",
            ScriptNodeKind::PlayAudioCue {
                cue_id: "cue_calm".to_owned(),
            },
        ),
    ];
    graph.edges = vec![
        ScriptEdge::new("n_phase2", "exec", "n_cmp", "exec"),
        ScriptEdge::new("n_phase2", "phase", "n_cmp", "value"),
        ScriptEdge::new("n_cmp", "true", "n_audio", "exec"),
        ScriptEdge::new("n_cmp", "true", "n_vfx", "exec"),
        ScriptEdge::new("n_audio", "exec", "n_flag", "exec"),
        ScriptEdge::new("n_cmp", "false", "n_low_audio", "exec"),
    ];
    graph
}

#[test]
fn valid_scene_doc_passes_validation() {
    let mut doc = make_stage_scene();
    doc.script_graph = Some(make_boss_phase_graph());
    assert_eq!(doc.schema_version, SCENE_DOC_SCHEMA_VERSION);

    let report = validate_scene_doc(&doc);
    assert!(report.is_valid(), "unexpected issues: {report:?}");
    assert!(report.issues.is_empty());
    assert!(report.script_report.as_ref().is_some_and(|r| r.is_valid()));
}

#[test]
fn invalid_scene_doc_catches_dangling_parent_cycles_and_bad_transforms() {
    let mut doc = EfSceneDoc::new("broken-scene", "Broken Scene");

    let mut dup_a = SceneNode::new("dup", "First", NodeKind::TabletopProp);
    dup_a.transform.rotation_xyzw = [0.0, 0.0, 0.0, 1.5]; // non-unit quaternion
    let mut dup_b = SceneNode::new("dup", "Second", NodeKind::TabletopProp);
    dup_b.transform.scale = [1.0, 0.0, 1.0]; // non-positive scale

    let mut dangling = SceneNode::new("orphan", "Orphan", NodeKind::VfxAnchor);
    dangling.parent_id = Some("missing_parent".to_owned());

    let mut cyc_a = SceneNode::new("cyc_a", "Cycle A", NodeKind::StageRoot);
    cyc_a.parent_id = Some("cyc_b".to_owned());
    let mut cyc_b = SceneNode::new("cyc_b", "Cycle B", NodeKind::StageRoot);
    cyc_b.parent_id = Some("cyc_a".to_owned());

    let mut self_cyc = SceneNode::new("self_cyc", "Self", NodeKind::StageRoot);
    self_cyc.parent_id = Some("self_cyc".to_owned());

    let mut nan_node = SceneNode::new("nan_node", "NaN", NodeKind::LightFixture);
    nan_node.transform.translation = [f32::NAN, 0.0, 0.0];

    doc.nodes = vec![dup_a, dup_b, dangling, cyc_a, cyc_b, self_cyc, nan_node];

    let report = validate_scene_doc(&doc);
    assert!(!report.is_valid());
    let codes: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"duplicate_node_id"), "codes={codes:?}");
    assert!(codes.contains(&"dangling_parent"), "codes={codes:?}");
    assert!(codes.contains(&"parent_cycle"), "codes={codes:?}");
    assert!(codes.contains(&"invalid_transform"), "codes={codes:?}");
    assert!(
        report
            .issues
            .iter()
            .filter(|i| i.code == "invalid_transform")
            .count()
            >= 3
    );
}

#[test]
fn undo_redo_multi_step_round_trip_restores_exact_digest() {
    let mut doc = make_stage_scene();
    let mut history = SceneHistoryStack::default();

    let mut digests = vec![compute_scene_digest(&doc)];

    let extra_prop = SceneNode::new("prop_chalice", "Chalice", NodeKind::TabletopProp);
    let commands = vec![
        SceneEditCommand::AddNode {
            node: extra_prop,
            index: None,
        },
        SceneEditCommand::ReparentNode {
            node_id: "prop_chalice".to_owned(),
            parent_id: Some("table".to_owned()),
        },
        SceneEditCommand::SetTransform {
            node_id: "prop_chalice".to_owned(),
            transform: Transform3D {
                translation: [0.3, 0.0, -0.2],
                rotation_xyzw: [
                    0.0,
                    std::f32::consts::FRAC_1_SQRT_2,
                    0.0,
                    std::f32::consts::FRAC_1_SQRT_2,
                ],
                scale: [1.2, 1.2, 1.2],
            },
        },
        SceneEditCommand::RenameNode {
            node_id: "prop_chalice".to_owned(),
            name: "Gilded Chalice".to_owned(),
        },
        SceneEditCommand::SetProperty {
            node_id: "prop_chalice".to_owned(),
            key: "interactive".to_owned(),
            value: Some(PropertyValue::Bool(true)),
        },
        SceneEditCommand::SetVisibility {
            node_id: "prop_chalice".to_owned(),
            visibility: VisibilityMode::Hidden,
        },
        SceneEditCommand::SetProperty {
            node_id: "prop_chalice".to_owned(),
            key: "interactive".to_owned(),
            value: None,
        },
        SceneEditCommand::RemoveNode {
            node_id: "prop_chalice".to_owned(),
        },
    ];

    for cmd in commands {
        let outcome = apply_edit(&mut doc, &mut history, cmd).expect("edit should succeed");
        assert_eq!(outcome.digest_before, *digests.last().expect("has digest"));
        digests.push(outcome.digest_after);
    }

    assert_eq!(history.undo_len(), digests.len() - 1);
    assert_eq!(history.redo_len(), 0);

    // Undo every edit and verify exact digest restoration at each intermediate step.
    for step in (0..digests.len() - 1).rev() {
        let outcome = undo(&mut doc, &mut history).expect("undo should succeed");
        assert_eq!(
            outcome.digest_after, digests[step],
            "mismatch at undo step {step}"
        );
        assert_eq!(compute_scene_digest(&doc), digests[step]);
    }
    assert_eq!(
        undo(&mut doc, &mut history),
        Err(SceneStudioError::NothingToUndo)
    );

    // Redo every edit and verify exact digest restoration forward.
    for (step, expected_digest) in digests.iter().enumerate().skip(1) {
        let outcome = redo(&mut doc, &mut history).expect("redo should succeed");
        assert_eq!(
            outcome.digest_after, *expected_digest,
            "mismatch at redo step {step}"
        );
    }
    assert_eq!(
        redo(&mut doc, &mut history),
        Err(SceneStudioError::NothingToRedo)
    );

    // Undo twice, then apply a new edit: redo stack must clear.
    let _u1 = undo(&mut doc, &mut history).expect("undo 1");
    let _u2 = undo(&mut doc, &mut history).expect("undo 2");
    assert_eq!(history.redo_len(), 2);
    let _new = apply_edit(
        &mut doc,
        &mut history,
        SceneEditCommand::SetVisibility {
            node_id: "table".to_owned(),
            visibility: VisibilityMode::Hidden,
        },
    )
    .expect("branch edit");
    assert_eq!(history.redo_len(), 0);
}

#[test]
fn failed_edits_do_not_mutate_document_or_history() {
    let mut doc = make_stage_scene();
    let mut history = SceneHistoryStack::default();
    let initial_digest = compute_scene_digest(&doc);

    // Cannot remove a node that still has children.
    let err = apply_edit(
        &mut doc,
        &mut history,
        SceneEditCommand::RemoveNode {
            node_id: "root".to_owned(),
        },
    );
    assert!(matches!(err, Err(SceneStudioError::InvalidEdit { .. })));

    // Cannot introduce a parent cycle via reparent.
    let err = apply_edit(
        &mut doc,
        &mut history,
        SceneEditCommand::ReparentNode {
            node_id: "root".to_owned(),
            parent_id: Some("vfx_center".to_owned()),
        },
    );
    assert!(matches!(err, Err(SceneStudioError::ParentCycle { .. })));

    // Cannot set non-unit quaternion.
    let err = apply_edit(
        &mut doc,
        &mut history,
        SceneEditCommand::SetTransform {
            node_id: "table".to_owned(),
            transform: Transform3D {
                translation: [0.0; 3],
                rotation_xyzw: [2.0, 0.0, 0.0, 0.0],
                scale: [1.0; 3],
            },
        },
    );
    assert!(matches!(
        err,
        Err(SceneStudioError::InvalidTransform { .. })
    ));

    assert_eq!(compute_scene_digest(&doc), initial_digest);
    assert_eq!(history.undo_len(), 0);
}

#[test]
fn bounded_history_prunes_oldest_entries() {
    let mut doc = make_stage_scene();
    let mut history = SceneHistoryStack::new(2);

    for i in 1..=5 {
        let _out = apply_edit(
            &mut doc,
            &mut history,
            SceneEditCommand::RenameNode {
                node_id: "table".to_owned(),
                name: format!("Table v{i}"),
            },
        )
        .expect("rename");
    }

    assert_eq!(history.undo_len(), 2);
    let _u1 = undo(&mut doc, &mut history).expect("undo 1");
    assert_eq!(
        doc.find_node("table").map(|n| n.name.as_str()),
        Some("Table v4")
    );
    let _u2 = undo(&mut doc, &mut history).expect("undo 2");
    assert_eq!(
        doc.find_node("table").map(|n| n.name.as_str()),
        Some("Table v3")
    );
    assert_eq!(
        undo(&mut doc, &mut history),
        Err(SceneStudioError::NothingToUndo)
    );
}

#[test]
fn script_graph_validation_catches_type_mismatch_dangling_arity_and_cycles() {
    let mut graph = SceneScriptGraph::new("invalid-graph");
    let mut multi_in = ScriptNode::with_default_ports(
        "cmp",
        "Compare",
        ScriptNodeKind::CompareInt {
            op: CompareOp::Eq,
            rhs: 1,
        },
    );
    multi_in
        .inputs
        .push(ScriptPort::new("extra_bool", PortType::Bool));

    graph.nodes = vec![
        ScriptNode::with_default_ports(
            "src_a",
            "Phase A",
            ScriptNodeKind::OnBossPhase { phase: 1 },
        ),
        ScriptNode::with_default_ports(
            "src_b",
            "Phase B",
            ScriptNodeKind::OnBossPhase { phase: 2 },
        ),
        ScriptNode::with_default_ports(
            "trig",
            "Trigger",
            ScriptNodeKind::OnTriggerEnter {
                trigger_id: "zone_a".to_owned(),
            },
        ),
        multi_in,
        ScriptNode::with_default_ports("cyc_1", "Delay 1", ScriptNodeKind::DelayTicks { ticks: 1 }),
        ScriptNode::with_default_ports("cyc_2", "Delay 2", ScriptNodeKind::DelayTicks { ticks: 1 }),
    ];

    graph.edges = vec![
        // Multiple data sources into cmp.value.
        ScriptEdge::new("src_a", "phase", "cmp", "value"),
        ScriptEdge::new("src_b", "phase", "cmp", "value"),
        // PortType mismatch: Text -> Bool.
        ScriptEdge::new("trig", "trigger_id", "cmp", "extra_bool"),
        // Dangling node and dangling port.
        ScriptEdge::new("missing_node", "exec", "cmp", "exec"),
        ScriptEdge::new("src_a", "nonexistent", "cmp", "exec"),
        // Directed cycle between cyc_1 and cyc_2.
        ScriptEdge::new("cyc_1", "exec", "cyc_2", "exec"),
        ScriptEdge::new("cyc_2", "exec", "cyc_1", "exec"),
    ];

    let report = validate_script_graph(&graph);
    assert!(!report.is_valid());
    assert_eq!(
        report.cycle_nodes,
        vec!["cyc_1".to_owned(), "cyc_2".to_owned()]
    );

    let codes: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains(&"multiple_data_sources"), "codes={codes:?}");
    assert!(codes.contains(&"port_type_mismatch"), "codes={codes:?}");
    assert!(codes.contains(&"dangling_node"), "codes={codes:?}");
    assert!(codes.contains(&"dangling_port"), "codes={codes:?}");
    assert!(codes.contains(&"cycle_detected"), "codes={codes:?}");
}

#[test]
fn deterministic_trigger_evaluation_boss_phase_and_pure_data_branch() {
    let graph = make_boss_phase_graph();
    let report = validate_script_graph(&graph);
    assert!(report.is_valid());

    let mut state = ScriptEvalState::default();
    let actions = evaluate_script_event(&graph, &ScriptEvent::BossPhase { phase: 2 }, &mut state)
        .expect("eval should succeed");

    assert_eq!(
        actions,
        vec![
            EmittedAction::AudioCue {
                cue_id: "cue_boss_phase2_theme".to_owned(),
            },
            EmittedAction::SetFlag {
                flag: "boss_enraged".to_owned(),
                value: true,
            },
            EmittedAction::VfxCue {
                cue_id: "vfx_phase2_burst".to_owned(),
                anchor_id: Some("vfx_center".to_owned()),
            },
        ]
    );
    assert_eq!(state.flags.get("boss_enraged"), Some(&true));
    assert_eq!(state.emitted_actions, actions);

    // Non-matching phase emits zero actions.
    let mut state2 = ScriptEvalState::default();
    let none = evaluate_script_event(&graph, &ScriptEvent::BossPhase { phase: 1 }, &mut state2)
        .expect("eval should succeed");
    assert!(none.is_empty());

    // DialogueBeat delay/stage/visibility chain.
    let mut chain = SceneScriptGraph::new("dialogue-chain");
    chain.nodes = vec![
        ScriptNode::with_default_ports(
            "beat",
            "Beat 1",
            ScriptNodeKind::OnDialogueBeat {
                beat_id: "beat_open".to_owned(),
            },
        ),
        ScriptNode::with_default_ports("delay", "Pause", ScriptNodeKind::DelayTicks { ticks: 6 }),
        ScriptNode::with_default_ports(
            "stage",
            "Camera Push",
            ScriptNodeKind::EmitStageCue {
                cue_id: "cam_push_in".to_owned(),
            },
        ),
        ScriptNode::with_default_ports(
            "vis",
            "Show Actor",
            ScriptNodeKind::SetVisibility {
                node_id: "actor_lead".to_owned(),
                visibility: VisibilityMode::Visible,
            },
        ),
    ];
    chain.edges = vec![
        ScriptEdge::new("beat", "exec", "delay", "exec"),
        ScriptEdge::new("delay", "exec", "stage", "exec"),
        ScriptEdge::new("stage", "exec", "vis", "exec"),
    ];
    let mut chain_state = ScriptEvalState::default();
    let chain_actions = evaluate_script_event(
        &chain,
        &ScriptEvent::DialogueBeat {
            beat_id: "beat_open".to_owned(),
        },
        &mut chain_state,
    )
    .expect("chain eval");
    assert_eq!(
        chain_actions,
        vec![
            EmittedAction::DelayScheduled {
                ticks: 6,
                source_node_id: "delay".to_owned(),
            },
            EmittedAction::StageCue {
                cue_id: "cam_push_in".to_owned(),
            },
            EmittedAction::SetVisibility {
                node_id: "actor_lead".to_owned(),
                visibility: VisibilityMode::Visible,
            },
        ]
    );

    // Step budget enforcement.
    let mut tight = ScriptEvalState {
        max_steps: 2,
        ..ScriptEvalState::default()
    };
    let err = evaluate_script_event(
        &chain,
        &ScriptEvent::DialogueBeat {
            beat_id: "beat_open".to_owned(),
        },
        &mut tight,
    );
    assert_eq!(
        err,
        Err(SceneStudioError::StepBudgetExceeded { max_steps: 2 })
    );
}

#[test]
fn pure_data_compare_int_feeds_branch_bool() {
    let mut graph = SceneScriptGraph::new("branch-bool-data");
    graph.nodes = vec![
        ScriptNode::with_default_ports(
            "enter",
            "On Boss Phase 3",
            ScriptNodeKind::OnBossPhase { phase: 3 },
        ),
        ScriptNode::with_default_ports(
            "cmp",
            "Phase == 3",
            ScriptNodeKind::CompareInt {
                op: CompareOp::Eq,
                rhs: 3,
            },
        ),
        ScriptNode::with_default_ports("branch", "Branch", ScriptNodeKind::BranchBool),
        ScriptNode::with_default_ports(
            "stage_true",
            "True Cue",
            ScriptNodeKind::EmitStageCue {
                cue_id: "cue_true".to_owned(),
            },
        ),
        ScriptNode::with_default_ports(
            "stage_false",
            "False Cue",
            ScriptNodeKind::EmitStageCue {
                cue_id: "cue_false".to_owned(),
            },
        ),
    ];
    graph.edges = vec![
        // cmp has NO incoming exec edge; it runs purely via data edge.
        ScriptEdge::new("enter", "phase", "cmp", "value"),
        ScriptEdge::new("cmp", "result", "branch", "condition"),
        ScriptEdge::new("enter", "exec", "branch", "exec"),
        ScriptEdge::new("branch", "true", "stage_true", "exec"),
        ScriptEdge::new("branch", "false", "stage_false", "exec"),
    ];

    let report = validate_script_graph(&graph);
    assert!(report.is_valid(), "unexpected issues: {report:?}");

    let mut state = ScriptEvalState::default();
    let actions = evaluate_script_event(&graph, &ScriptEvent::BossPhase { phase: 3 }, &mut state)
        .expect("eval should succeed");
    assert_eq!(
        actions,
        vec![EmittedAction::StageCue {
            cue_id: "cue_true".to_owned(),
        }]
    );
}

#[test]
fn headless_bevy_scene_studio_plugin_processes_events() {
    let mut doc = make_stage_scene();
    doc.script_graph = Some(make_boss_phase_graph());

    let mut app = build_headless_scene_studio_app();
    app.insert_resource(ActiveSceneDoc(doc));
    app.init_resource::<ActiveSceneHistory>();

    app.world_mut()
        .write_message(PendingScriptEvent(ScriptEvent::BossPhase { phase: 2 }));
    app.update();

    let runtime = app.world().resource::<SceneScriptRuntime>();
    assert_eq!(runtime.processed_events, 1);
    assert!(runtime.last_error.is_none());
    assert_eq!(runtime.eval_state.flags.get("boss_enraged"), Some(&true));
    assert_eq!(runtime.eval_state.emitted_actions.len(), 3);

    // Also verify direct App construction matches the prompt pattern.
    let mut direct = App::new();
    direct.add_plugins((MinimalPlugins, StatesPlugin, SceneStudioPlugin));
    direct
        .world_mut()
        .resource_mut::<ActiveSceneDoc>()
        .0
        .script_graph = Some(make_boss_phase_graph());
    let mut writer = direct
        .world_mut()
        .resource_mut::<bevy::prelude::Messages<PendingScriptEvent>>();
    let _id = writer.write(PendingScriptEvent(ScriptEvent::BossPhase { phase: 2 }));
    direct.update();
    let direct_rt = direct.world().resource::<SceneScriptRuntime>();
    assert_eq!(direct_rt.processed_events, 1);
}

#[test]
fn serde_json_round_trip_preserves_digest_and_history() {
    let mut doc = make_stage_scene();
    doc.script_graph = Some(make_boss_phase_graph());
    let original_digest = compute_scene_digest(&doc);

    let json = serde_json::to_string_pretty(&doc).expect("serialize doc");
    let decoded: EfSceneDoc = serde_json::from_str(&json).expect("deserialize doc");
    assert_eq!(decoded, doc);
    assert_eq!(compute_scene_digest(&decoded), original_digest);

    let mut history = SceneHistoryStack::default();
    let mut working = doc.clone();
    let _out = apply_edit(
        &mut working,
        &mut history,
        SceneEditCommand::RenameNode {
            node_id: "table".to_owned(),
            name: "Renamed Tabletop".to_owned(),
        },
    )
    .expect("edit");

    let hist_json = serde_json::to_string(&history).expect("serialize history");
    let mut hist_decoded: SceneHistoryStack =
        serde_json::from_str(&hist_json).expect("deserialize history");
    assert_eq!(hist_decoded, history);

    let _undone = undo(&mut working, &mut hist_decoded).expect("undo after deserialize");
    assert_eq!(compute_scene_digest(&working), original_digest);
}
