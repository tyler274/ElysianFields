#![forbid(unsafe_code)]
//! Regression tests for ef-diff-gui audit fixes.

use std::collections::BTreeMap;

use ef_diff_gui::script_replay::MAX_SCRIPT_ACTIONS;
use ef_diff_gui::{
    DiffGuiError, GuiDiffKind, GuiInputAction, GuiInteractionScript, GuiNodeSnapshot,
    GuiTreeSnapshot, audit_gui_snapshot_a11y, compute_tree_hash, diff_gui_snapshots,
    replay_gui_script,
};
use ef_mtg_tutorial::GuidanceLevel;

fn make_snapshot(
    active_mode: &str,
    guidance_level: &str,
    nodes: Vec<GuiNodeSnapshot>,
) -> GuiTreeSnapshot {
    let mut role_counts = BTreeMap::new();
    for node in &nodes {
        *role_counts.entry(node.role.clone()).or_insert(0) += 1;
    }
    let tree_hash = compute_tree_hash(0, active_mode, guidance_level, &role_counts, &nodes);
    GuiTreeSnapshot {
        frame_index: 0,
        active_mode: active_mode.to_owned(),
        guidance_level: guidance_level.to_owned(),
        accesskit_role_counts: role_counts,
        nodes,
        tree_hash,
    }
}

fn node(id: &str, role: &str, label: &str, tooltip: Option<&str>) -> GuiNodeSnapshot {
    GuiNodeSnapshot {
        node_id: id.to_owned(),
        role: role.to_owned(),
        label: label.to_owned(),
        mode_state: "ParlorCarHub".to_owned(),
        focusable: false,
        tooltip_text: tooltip.map(str::to_owned),
    }
}

#[test]
fn diff_gui_snapshots_detects_mode_guidance_and_duplicate_node_ids() {
    let base = make_snapshot("ParlorCarHub", "HandHeld", vec![]);
    let mode_changed = make_snapshot("StoryDuel", "HandHeld", vec![]);
    let mode_diff = diff_gui_snapshots(&base, &mode_changed);
    assert!(!mode_diff.identical);
    assert!(
        mode_diff
            .entries
            .iter()
            .any(|e| e.node_id == "<tree>" && e.field == "active_mode")
    );

    let guidance_changed = make_snapshot("ParlorCarHub", "Experienced", vec![]);
    let guidance_diff = diff_gui_snapshots(&base, &guidance_changed);
    assert!(!guidance_diff.identical);
    assert!(
        guidance_diff
            .entries
            .iter()
            .any(|e| e.node_id == "<tree>" && e.field == "guidance_level")
    );

    let single = make_snapshot(
        "ParlorCarHub",
        "HandHeld",
        vec![node("shell.btn", "Button", "Play", None)],
    );
    let duplicate = make_snapshot(
        "ParlorCarHub",
        "HandHeld",
        vec![
            node("shell.btn", "Button", "Play", None),
            node("shell.btn", "Button", "Shadow", None),
        ],
    );
    let dup_diff = diff_gui_snapshots(&single, &duplicate);
    assert!(!dup_diff.identical);
    assert!(
        dup_diff
            .entries
            .iter()
            .any(|e| e.node_id == "shell.btn" && e.kind == GuiDiffKind::Added)
    );
}

#[test]
fn compute_tree_hash_prevents_delimiter_injection() {
    let roles = BTreeMap::new();
    let n1 = vec![node("a", "Region", "x|ParlorCarHub|1|y", None)];
    let n2 = vec![node("a|Region|x", "ParlorCarHub", "1|y", None)];
    let h1 = compute_tree_hash(0, "ParlorCarHub", "HandHeld", &roles, &n1);
    let h2 = compute_tree_hash(0, "ParlorCarHub", "HandHeld", &roles, &n2);
    assert_ne!(h1, h2);

    let h_mode_a = compute_tree_hash(0, "A|B", "C", &roles, &[]);
    let h_mode_b = compute_tree_hash(0, "A", "B|C", &roles, &[]);
    assert_ne!(h_mode_a, h_mode_b);
}

#[test]
fn replay_gui_script_rejects_non_finite_gizmo_delta_and_oversized_scripts() {
    for bad_delta in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let script = GuiInteractionScript {
            script_id: "bad-delta".to_owned(),
            initial_guidance: GuidanceLevel::HandHeld,
            actions: vec![GuiInputAction::GizmoDragAndUndo { delta: bad_delta }],
        };
        assert!(matches!(
            replay_gui_script(&script),
            Err(DiffGuiError::SceneParity(_))
        ));
    }

    let oversized = GuiInteractionScript {
        script_id: "too-many".to_owned(),
        initial_guidance: GuidanceLevel::HandHeld,
        actions: vec![GuiInputAction::CheckAutoTap; MAX_SCRIPT_ACTIONS + 1],
    };
    assert!(matches!(
        replay_gui_script(&oversized),
        Err(DiffGuiError::ScenarioFailed { .. })
    ));
}

#[test]
fn a11y_audit_catches_zero_width_obfuscated_clinic_leak_and_role_field() {
    let snap = make_snapshot(
        "ParlorCarHub",
        "HandHeld",
        vec![
            node("shell.root", "Region", "Parlor", None),
            node(
                "shell.hidden",
                "Status",
                "dormant\u{200B}_clinic panel",
                None,
            ),
            node("shell.role_leak", "clinical_domain", "OK", None),
        ],
    );
    let violations = audit_gui_snapshot_a11y(&snap);
    assert!(
        violations
            .iter()
            .any(|v| v.node_id == "shell.hidden" && v.rule == "dormant_clinic_leak")
    );
    assert!(
        violations
            .iter()
            .any(|v| v.node_id == "shell.role_leak" && v.rule == "dormant_clinic_leak")
    );
}
