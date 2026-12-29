//! G143.47 QA suite for `ef-diff-gui`.
//!
//! Covers non-finite gizmo drag rejection, strict split-pane/zoom/region bounds
//! validation with pure-ASCII error formatting, and zero-width/bidi clinic-leak
//! plus duplicate/empty-label accessibility auditing.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_diff_gui::{
    DiffPaneBoundsConfig, DiffPaneBoundsError, GuiDiffEntry, GuiDiffKind, GuiDiffReport,
    GuiInputAction, GuiInteractionScript, GuiNodeSnapshot, GuiTreeSnapshot, MAX_DIFF_REGIONS_CAP,
    MAX_SPLIT_RATIO_BPS, MAX_ZOOM_FACTOR_BPS, MIN_DIFF_REGIONS_CAP, MIN_SPLIT_RATIO_BPS,
    MIN_ZOOM_FACTOR_BPS, SPLIT_RATIO_TOTAL_BPS, SplitPaneRatios, audit_gui_snapshot_a11y,
    bounded_diff_report_entries, build_clamped_pane_bounds, replay_gui_script,
    validate_pane_bounds,
};
use ef_mtg_tutorial::GuidanceLevel;

#[test]
fn gizmo_drag_rejects_non_finite_delta_and_pane_bounds_validate_strictly() {
    for bad_delta in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let script = GuiInteractionScript {
            script_id: "non-finite-gizmo".to_owned(),
            initial_guidance: GuidanceLevel::HandHeld,
            actions: vec![GuiInputAction::GizmoDragAndUndo { delta: bad_delta }],
        };
        let err = replay_gui_script(&script).expect_err("non-finite gizmo delta must fail");
        assert!(err.to_string().is_ascii());
        assert!(err.to_string().contains("finite"));
    }

    let clamped = build_clamped_pane_bounds(0, u32::MAX, 0);
    assert!(validate_pane_bounds(&clamped).is_ok());
    assert_eq!(clamped.split_ratios.left_bps, MIN_SPLIT_RATIO_BPS);
    assert_eq!(clamped.split_ratios.right_bps, MAX_SPLIT_RATIO_BPS);
    assert_eq!(clamped.max_highlighted_regions, MAX_DIFF_REGIONS_CAP);
    assert_eq!(clamped.zoom_factor_bps, MIN_ZOOM_FACTOR_BPS);

    let bad_configs = [
        DiffPaneBoundsConfig {
            split_ratios: SplitPaneRatios {
                left_bps: MIN_SPLIT_RATIO_BPS - 1,
                right_bps: MAX_SPLIT_RATIO_BPS + 1,
            },
            ..DiffPaneBoundsConfig::default()
        },
        DiffPaneBoundsConfig {
            split_ratios: SplitPaneRatios {
                left_bps: 4_000,
                right_bps: 4_000,
            },
            ..DiffPaneBoundsConfig::default()
        },
        DiffPaneBoundsConfig {
            max_highlighted_regions: MIN_DIFF_REGIONS_CAP - 1,
            ..DiffPaneBoundsConfig::default()
        },
        DiffPaneBoundsConfig {
            zoom_factor_bps: MAX_ZOOM_FACTOR_BPS + 1,
            ..DiffPaneBoundsConfig::default()
        },
    ];
    for cfg in &bad_configs {
        let err = validate_pane_bounds(cfg).expect_err("invalid pane bounds");
        assert!(err.to_string().is_ascii());
    }
    assert!(matches!(
        validate_pane_bounds(&bad_configs[1]),
        Err(DiffPaneBoundsError::SplitRatioSumMismatch {
            expected_total_bps: SPLIT_RATIO_TOTAL_BPS,
            ..
        })
    ));
}

#[test]
fn a11y_audit_catches_obfuscated_clinic_leak_empty_label_duplicates_and_caps_entries() {
    let obf_clinic = "dorm\u{200B}ant\u{00AD}cl\u{202E}inic".to_owned();
    let snap = GuiTreeSnapshot {
        frame_index: 0,
        active_mode: "ParlorCarHub".to_owned(),
        guidance_level: "HandHeld".to_owned(),
        accesskit_role_counts: BTreeMap::new(),
        nodes: vec![
            GuiNodeSnapshot {
                node_id: "dup".to_owned(),
                role: "Button".to_owned(),
                label: "   ".to_owned(),
                mode_state: "ParlorCarHub".to_owned(),
                focusable: true,
                tooltip_text: None,
            },
            GuiNodeSnapshot {
                node_id: "dup".to_owned(),
                role: "Status".to_owned(),
                label: "OK".to_owned(),
                mode_state: "ParlorCarHub".to_owned(),
                focusable: false,
                tooltip_text: Some(obf_clinic),
            },
        ],
        tree_hash: 0,
    };

    let violations = audit_gui_snapshot_a11y(&snap);
    for rule in [
        "empty_label",
        "duplicate_node_id",
        "dormant_clinic_leak",
        "missing_landmark_role",
    ] {
        assert!(
            violations.iter().any(|v| v.rule == rule),
            "missing expected violation rule `{rule}` in {violations:?}"
        );
    }
    assert!(violations.iter().all(|v| v.detail.is_ascii()));

    let report = GuiDiffReport {
        identical: false,
        entries: (0..5)
            .map(|i| GuiDiffEntry {
                node_id: format!("n{i}"),
                field: "label".to_owned(),
                kind: GuiDiffKind::Changed,
                before: Some("a".to_owned()),
                after: Some("b".to_owned()),
            })
            .collect(),
        baseline_hash: 1,
        candidate_hash: 2,
    };
    assert_eq!(bounded_diff_report_entries(&report, 0).len(), 1);
    assert_eq!(bounded_diff_report_entries(&report, 3).len(), 3);
    assert_eq!(bounded_diff_report_entries(&report, 99).len(), 5);
}
