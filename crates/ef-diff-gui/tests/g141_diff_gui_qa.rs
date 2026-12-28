#![forbid(unsafe_code)]
//! G141.74 QA integration tests for `ef-diff-gui`.
//!
//! Covers differential GUI snapshot comparison edge cases, malformed JSON rejection,
//! accessibility & clinic-isolation boundaries, empty-script replay determinism,
//! and clean-room output checks.

use std::collections::BTreeMap;

use ef_diff_gui::{
    DiffPaneBoundsConfig, GuiDiffKind, GuiDiffReport, GuiDiffSuiteReport, GuiInteractionScript,
    GuiNodeSnapshot, GuiReplayTrace, GuiTreeSnapshot, audit_gui_snapshot_a11y, compute_tree_hash,
    diff_gui_snapshots, replay_gui_script, run_gui_diff_suite,
};
use ef_mtg_tutorial::GuidanceLevel;

fn make_node(
    id: &str,
    role: &str,
    label: &str,
    mode: &str,
    focusable: bool,
    tooltip: Option<&str>,
) -> GuiNodeSnapshot {
    GuiNodeSnapshot {
        node_id: id.to_owned(),
        role: role.to_owned(),
        label: label.to_owned(),
        mode_state: mode.to_owned(),
        focusable,
        tooltip_text: tooltip.map(str::to_owned),
    }
}

fn make_tree(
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
fn snapshot_diff_covers_removed_focusable_tooltip_and_frame_index_behavior() {
    let base = make_tree(
        0,
        "ParlorCarHub",
        "HandHeld",
        vec![
            make_node("root", "Main", "Hub", "ParlorCarHub", false, None),
            make_node(
                "btn",
                "Button",
                "Play",
                "ParlorCarHub",
                true,
                Some("Enter duel"),
            ),
            make_node("old", "Status", "Legacy", "ParlorCarHub", false, None),
        ],
    );

    let same_frame_zero_drift = diff_gui_snapshots(&base, &base);
    assert!(same_frame_zero_drift.identical);
    assert!(same_frame_zero_drift.entries.is_empty());
    assert_eq!(
        same_frame_zero_drift.baseline_hash,
        same_frame_zero_drift.candidate_hash
    );

    // Differing only in frame_index changes tree_hash while structural diff remains identical.
    let next_frame = make_tree(1, "ParlorCarHub", "HandHeld", base.nodes.clone());
    let frame_only_diff = diff_gui_snapshots(&base, &next_frame);
    assert!(frame_only_diff.identical);
    assert_ne!(
        frame_only_diff.baseline_hash,
        frame_only_diff.candidate_hash
    );

    // Detect removed node, focusable flip, role change, mode_state change, and tooltip removal.
    let cand = make_tree(
        0,
        "ParlorCarHub",
        "HandHeld",
        vec![
            make_node("root", "Main", "Hub", "ParlorCarHub", false, None),
            make_node("btn", "Link", "Play", "StoryDuel", false, None),
        ],
    );
    let diff = diff_gui_snapshots(&base, &cand);
    assert!(!diff.identical);
    assert!(
        diff.entries
            .iter()
            .any(|e| e.node_id == "old" && e.kind == GuiDiffKind::Removed)
    );
    for field in ["role", "mode_state", "focusable", "tooltip_text"] {
        assert!(
            diff.entries
                .iter()
                .any(|e| e.node_id == "btn" && e.field == field && e.kind == GuiDiffKind::Changed),
            "missing changed entry for field `{field}`"
        );
    }
}

#[test]
fn malformed_json_rejection_and_a11y_clinic_mode_boundaries() {
    assert!(serde_json::from_str::<GuiTreeSnapshot>("{bad").is_err());
    assert!(serde_json::from_str::<GuiNodeSnapshot>("{\"node_id\":\"a\"}").is_err());
    assert!(serde_json::from_str::<GuiDiffReport>("[]").is_err());
    assert!(serde_json::from_str::<GuiInteractionScript>("{\"script_id\":\"x\"}").is_err());
    assert!(serde_json::from_str::<GuiReplayTrace>("null").is_err());
    assert!(serde_json::from_str::<GuiDiffSuiteReport>("{\"passed\":true}").is_err());
    assert!(serde_json::from_str::<DiffPaneBoundsConfig>("{}").is_err());

    // Clinic tokens are permitted strictly inside DormantClinicCartridge mode.
    let clinic_snap = make_tree(
        0,
        "DormantClinicCartridge",
        "HandHeld",
        vec![make_node(
            "clinic.root",
            "Dialog",
            "Dormant Clinic Cartridge",
            "DormantClinicCartridge",
            false,
            Some("clinical_domain sandbox"),
        )],
    );
    assert!(audit_gui_snapshot_a11y(&clinic_snap).is_empty());

    // Outside clinic mode, tooltip_text and node_id leaks must be flagged.
    let leaked_snap = make_tree(
        0,
        "ParlorCarHub",
        "HandHeld",
        vec![
            make_node("nav", "Navigation", "Sidebar", "ParlorCarHub", false, None),
            make_node(
                "clinic_workflow_card",
                "Status",
                "Safe Label",
                "ParlorCarHub",
                false,
                None,
            ),
            make_node(
                "tip_leak",
                "Button",
                "Open",
                "ParlorCarHub",
                true,
                Some("Opens dormant-clinic or clinical domain view"),
            ),
        ],
    );
    let violations = audit_gui_snapshot_a11y(&leaked_snap);
    assert!(
        violations
            .iter()
            .any(|v| v.node_id == "clinic_workflow_card" && v.rule == "dormant_clinic_leak")
    );
    assert!(
        violations
            .iter()
            .any(|v| v.node_id == "tip_leak" && v.rule == "dormant_clinic_leak")
    );
    assert!(!violations.iter().any(|v| v.rule == "missing_landmark_role"));
}

#[test]
fn empty_script_replay_is_deterministic_and_suite_json_is_clean_room() {
    let script = GuiInteractionScript {
        script_id: "empty-frame-zero".to_owned(),
        initial_guidance: GuidanceLevel::Experienced,
        actions: Vec::new(),
    };
    let trace_a = replay_gui_script(&script).expect("empty script a");
    let trace_b = replay_gui_script(&script).expect("empty script b");
    assert_eq!(trace_a.frames.len(), 1);
    assert!(trace_a.a11y_violations.is_empty());
    assert_eq!(trace_a, trace_b);
    assert_eq!(trace_a.trace_hash, trace_b.trace_hash);

    let suite = run_gui_diff_suite().expect("gui diff suite");
    let json = serde_json::to_string(&suite).expect("serialize suite");
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
    let gated = concat!("nihi", "lux");
    assert!(!json.to_ascii_lowercase().contains(gated));
}

#[test]
fn role_counts_and_frame_index_diff_behavior_is_explicit() {
    let base = make_tree(
        2,
        "ParlorCarHub",
        "HandHeld",
        vec![
            make_node("root", "Region", "Hub", "ParlorCarHub", false, None),
            make_node("btn", "Button", "Play", "ParlorCarHub", true, None),
        ],
    );

    // Mutating accesskit_role_counts alone changes tree_hash while structural diff stays identical.
    let mut forged_counts = base.accesskit_role_counts.clone();
    let _ = forged_counts.insert("Button".to_owned(), 99);
    let forged_hash = compute_tree_hash(
        base.frame_index,
        &base.active_mode,
        &base.guidance_level,
        &forged_counts,
        &base.nodes,
    );
    let forged_snap = GuiTreeSnapshot {
        frame_index: base.frame_index,
        active_mode: base.active_mode.clone(),
        guidance_level: base.guidance_level.clone(),
        accesskit_role_counts: forged_counts,
        nodes: base.nodes.clone(),
        tree_hash: forged_hash,
    };
    let count_only_diff = diff_gui_snapshots(&base, &forged_snap);
    assert!(count_only_diff.identical);
    assert!(count_only_diff.entries.is_empty());
    assert_ne!(
        count_only_diff.baseline_hash,
        count_only_diff.candidate_hash
    );

    // Changing frame_index alone likewise changes tree_hash while structural diff stays identical.
    let next_frame = make_tree(3, "ParlorCarHub", "HandHeld", base.nodes.clone());
    let frame_diff = diff_gui_snapshots(&base, &next_frame);
    assert!(frame_diff.identical);
    assert!(frame_diff.entries.is_empty());
    assert_ne!(frame_diff.baseline_hash, frame_diff.candidate_hash);

    // Changing an actual node's role surfaces a structural Changed entry and alters both hashes.
    let role_changed = make_tree(
        2,
        "ParlorCarHub",
        "HandHeld",
        vec![
            make_node("root", "Region", "Hub", "ParlorCarHub", false, None),
            make_node("btn", "Link", "Play", "ParlorCarHub", true, None),
        ],
    );
    let role_diff = diff_gui_snapshots(&base, &role_changed);
    assert!(!role_diff.identical);
    assert_ne!(role_diff.baseline_hash, role_diff.candidate_hash);
    assert!(role_diff.entries.iter().any(|e| {
        e.node_id == "btn"
            && e.field == "role"
            && e.kind == GuiDiffKind::Changed
            && e.before.as_deref() == Some("Button")
            && e.after.as_deref() == Some("Link")
    }));
}
