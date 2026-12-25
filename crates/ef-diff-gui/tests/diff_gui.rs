//! Integration tests for `ef-diff-gui` headless Bevy GUI & AccessKit differential harness.

use std::collections::BTreeMap;

use ef_diff_gui::{
    GuiDiffKind, GuiDiffSuiteReport, GuiInputAction, GuiInteractionScript, GuiNodeSnapshot,
    GuiReplayTrace, GuiTreeSnapshot, audit_gui_snapshot_a11y, compute_tree_hash,
    diff_gui_snapshots, replay_gui_script, run_gui_diff_suite,
};
use ef_game_shell::GameModeState;
use ef_mtg_tutorial::GuidanceLevel;

fn make_snapshot(
    frame_index: usize,
    active_mode: &str,
    guidance_level: &str,
    nodes: Vec<GuiNodeSnapshot>,
) -> GuiTreeSnapshot {
    let mut role_counts = BTreeMap::new();
    for node in &nodes {
        *role_counts.entry(node.role.clone()).or_insert(0) += 1;
    }
    let tree_hash = compute_tree_hash(
        frame_index,
        active_mode,
        guidance_level,
        &role_counts,
        &nodes,
    );
    GuiTreeSnapshot {
        frame_index,
        active_mode: active_mode.to_owned(),
        guidance_level: guidance_level.to_owned(),
        accesskit_role_counts: role_counts,
        nodes,
        tree_hash,
    }
}

#[test]
fn canonical_suite_passes_with_zero_a11y_violations_and_distinct_guidance_matrix() {
    let report = run_gui_diff_suite().expect("canonical GUI diff suite should succeed");
    assert!(report.passed, "expected suite to pass: {report:#?}");
    assert!(
        report.guidance_matrix_distinct,
        "all 4 guidance tiers must produce distinct snapshots and tooltips"
    );
    assert_eq!(report.total_a11y_violations, 0);
    assert_eq!(report.scenarios.len(), 4);

    let names: Vec<&str> = report.scenarios.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "ModeNavigationAndClinicIsolation",
            "GuidanceTierDifferentialMatrix",
            "ArenaUxControlAndAutoTapParity",
            "SceneStudioGizmoUndoGuiParity",
        ]
    );
    for scenario in &report.scenarios {
        assert!(scenario.passed, "scenario {} failed", scenario.name);
        assert_eq!(scenario.a11y_violations, 0);
        assert!(scenario.frame_count >= 3);
        assert!(scenario.diff_entries_detected > 0);
        assert_ne!(scenario.trace_hash, 0);
    }
    assert_ne!(report.suite_hash, 0);
}

#[test]
fn suite_hash_is_repeatable_across_independent_runs() {
    let first = run_gui_diff_suite().expect("first run");
    let second = run_gui_diff_suite().expect("second run");
    assert_eq!(first.suite_hash, second.suite_hash);
    assert_eq!(first, second);
}

#[test]
fn a11y_audit_catches_missing_label_duplicate_id_missing_landmark_and_clinic_leak() {
    let bad_snapshot = make_snapshot(
        0,
        "ParlorCarHub",
        "HandHeld",
        vec![
            GuiNodeSnapshot {
                node_id: "shell.card".to_owned(),
                role: "Button".to_owned(),
                label: "   ".to_owned(),
                mode_state: "ParlorCarHub".to_owned(),
                focusable: true,
                tooltip_text: Some("Normal tooltip".to_owned()),
            },
            GuiNodeSnapshot {
                node_id: "shell.card".to_owned(),
                role: "Status".to_owned(),
                label: "DormantClinic Leak Banner".to_owned(),
                mode_state: "ParlorCarHub".to_owned(),
                focusable: false,
                tooltip_text: Some("clinic-workflow exposed".to_owned()),
            },
        ],
    );

    let violations = audit_gui_snapshot_a11y(&bad_snapshot);
    let rules: Vec<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
    assert!(
        rules.contains(&"empty_label"),
        "expected empty_label violation, got {violations:?}"
    );
    assert!(
        rules.contains(&"duplicate_node_id"),
        "expected duplicate_node_id violation, got {violations:?}"
    );
    assert!(
        rules.contains(&"missing_landmark_role"),
        "expected missing_landmark_role violation, got {violations:?}"
    );
    assert!(
        rules.contains(&"dormant_clinic_leak"),
        "expected dormant_clinic_leak violation, got {violations:?}"
    );
}

#[test]
fn a11y_audit_allows_dormant_clinic_label_inside_dormant_clinic_mode() {
    let clinic_snapshot = make_snapshot(
        1,
        "DormantClinicCartridge",
        "HandHeld",
        vec![GuiNodeSnapshot {
            node_id: "shell.root".to_owned(),
            role: "Region".to_owned(),
            label: "Dormant Clinic Cartridge".to_owned(),
            mode_state: "DormantClinicCartridge".to_owned(),
            focusable: false,
            tooltip_text: Some("Dormant clinic minigame cartridge gate.".to_owned()),
        }],
    );

    let violations = audit_gui_snapshot_a11y(&clinic_snapshot);
    assert!(
        violations.is_empty(),
        "expected zero violations inside DormantClinicCartridge mode, got {violations:?}"
    );
}

#[test]
fn diff_gui_snapshots_detects_added_removed_and_changed_nodes() {
    let baseline = make_snapshot(
        0,
        "ParlorCarHub",
        "HandHeld",
        vec![
            GuiNodeSnapshot {
                node_id: "node.keep".to_owned(),
                role: "Region".to_owned(),
                label: "Parlor Hub".to_owned(),
                mode_state: "ParlorCarHub".to_owned(),
                focusable: false,
                tooltip_text: Some("Ready".to_owned()),
            },
            GuiNodeSnapshot {
                node_id: "node.removed".to_owned(),
                role: "Button".to_owned(),
                label: "Old Button".to_owned(),
                mode_state: "ParlorCarHub".to_owned(),
                focusable: true,
                tooltip_text: None,
            },
        ],
    );

    let candidate = make_snapshot(
        1,
        "GuidedTutorial",
        "ContextualHints",
        vec![
            GuiNodeSnapshot {
                node_id: "node.keep".to_owned(),
                role: "Region".to_owned(),
                label: "Guided Tutorial".to_owned(),
                mode_state: "GuidedTutorial".to_owned(),
                focusable: true,
                tooltip_text: Some("Contextual hint active".to_owned()),
            },
            GuiNodeSnapshot {
                node_id: "node.added".to_owned(),
                role: "Status".to_owned(),
                label: "Hint Banner".to_owned(),
                mode_state: "GuidedTutorial".to_owned(),
                focusable: false,
                tooltip_text: Some("Tap a land".to_owned()),
            },
        ],
    );

    let report = diff_gui_snapshots(&baseline, &candidate);
    assert!(!report.identical);
    assert_eq!(report.baseline_hash, baseline.tree_hash);
    assert_eq!(report.candidate_hash, candidate.tree_hash);

    assert!(report.entries.iter().any(|e| {
        e.node_id == "node.added" && e.kind == GuiDiffKind::Added && e.field == "node"
    }));
    assert!(report.entries.iter().any(|e| {
        e.node_id == "node.removed" && e.kind == GuiDiffKind::Removed && e.field == "node"
    }));
    for changed_field in ["label", "mode_state", "focusable", "tooltip_text"] {
        assert!(
            report.entries.iter().any(|e| {
                e.node_id == "node.keep"
                    && e.kind == GuiDiffKind::Changed
                    && e.field == changed_field
            }),
            "expected Changed entry for field `{changed_field}` in {:?}",
            report.entries
        );
    }

    // Self-diff is strictly identical.
    let self_diff = diff_gui_snapshots(&baseline, &baseline);
    assert!(self_diff.identical);
    assert!(self_diff.entries.is_empty());
}

#[test]
fn replay_gui_script_covers_tutorial_step_and_gizmo_undo_parity() {
    let script = GuiInteractionScript {
        script_id: "tutorial-and-gizmo".to_owned(),
        initial_guidance: GuidanceLevel::HandHeld,
        actions: vec![
            GuiInputAction::NavigateMode(GameModeState::GuidedTutorial),
            GuiInputAction::StepTutorial,
            GuiInputAction::SetGuidance(GuidanceLevel::Experienced),
            GuiInputAction::GizmoDragAndUndo { delta: 0.62 },
        ],
    };

    let trace = replay_gui_script(&script).expect("replay should succeed");
    assert_eq!(trace.frames.len(), 5);
    assert!(trace.a11y_violations.is_empty());
    assert!(trace.notes.iter().any(|n| n.starts_with("step_tutorial:")));
    assert!(trace.notes.iter().any(|n| n.contains("snapped_x=0.50")));

    let trace_json = serde_json::to_string(&trace).expect("serialize trace");
    let decoded_trace: GuiReplayTrace = serde_json::from_str(&trace_json).expect("decode trace");
    assert_eq!(trace, decoded_trace);
}

#[test]
fn suite_report_and_script_round_trip_serde_json() {
    let report = run_gui_diff_suite().expect("suite should pass");
    let json = serde_json::to_string(&report).expect("serialize report");
    let decoded: GuiDiffSuiteReport = serde_json::from_str(&json).expect("deserialize report");
    assert_eq!(report, decoded);

    let script = GuiInteractionScript {
        script_id: "serde-round-trip".to_owned(),
        initial_guidance: GuidanceLevel::CoachOnDemand,
        actions: vec![
            GuiInputAction::NavigateMode(GameModeState::EndgameRoguelike),
            GuiInputAction::CheckAutoTap,
            GuiInputAction::GizmoDragAndUndo { delta: 1.37 },
        ],
    };
    let script_json = serde_json::to_string(&script).expect("serialize script");
    let decoded_script: GuiInteractionScript =
        serde_json::from_str(&script_json).expect("deserialize script");
    assert_eq!(script, decoded_script);
}
