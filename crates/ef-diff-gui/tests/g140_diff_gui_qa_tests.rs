#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_diff_gui::{
    DiffPaneBoundsConfig, DiffPaneBoundsError, GuiDiffKind, GuiDiffSuiteReport, GuiNodeSnapshot,
    GuiTreeSnapshot, MAX_DIFF_REGIONS_CAP, MAX_SPLIT_RATIO_BPS, MAX_ZOOM_FACTOR_BPS,
    MIN_DIFF_REGIONS_CAP, MIN_SPLIT_RATIO_BPS, MIN_ZOOM_FACTOR_BPS, SPLIT_RATIO_TOTAL_BPS,
    SplitPaneRatios, audit_gui_snapshot_a11y, bounded_diff_report_entries,
    build_clamped_pane_bounds, clamp_diff_region_cap, clamp_split_ratio_bps,
    clamp_visible_diff_regions, clamp_zoom_factor_bps, compute_split_pane_ratios,
    compute_tree_hash, diff_gui_snapshots, run_gui_diff_suite, validate_pane_bounds,
};

fn node(id: &str, role: &str, label: &str, mode: &str, tooltip: Option<&str>) -> GuiNodeSnapshot {
    GuiNodeSnapshot {
        node_id: id.to_owned(),
        role: role.to_owned(),
        label: label.to_owned(),
        mode_state: mode.to_owned(),
        focusable: true,
        tooltip_text: tooltip.map(ToOwned::to_owned),
    }
}

fn tree(active_mode: &str, mut nodes: Vec<GuiNodeSnapshot>) -> GuiTreeSnapshot {
    nodes.sort_by(|a, b| (&a.node_id, &a.role, &a.label).cmp(&(&b.node_id, &b.role, &b.label)));
    let mut role_counts = BTreeMap::new();
    for n in &nodes {
        *role_counts.entry(n.role.clone()).or_insert(0) += 1;
    }
    let guidance_level = "ContextualHints".to_owned();
    let tree_hash = compute_tree_hash(0, active_mode, &guidance_level, &role_counts, &nodes);
    GuiTreeSnapshot {
        frame_index: 0,
        active_mode: active_mode.to_owned(),
        guidance_level,
        accesskit_role_counts: role_counts,
        nodes,
        tree_hash,
    }
}

#[test]
fn pane_ratio_region_cap_and_zoom_bounds_fail_closed() {
    assert_eq!(SPLIT_RATIO_TOTAL_BPS, 10_000);
    assert_eq!(clamp_split_ratio_bps(0), MIN_SPLIT_RATIO_BPS);
    assert_eq!(clamp_split_ratio_bps(u32::MAX), MAX_SPLIT_RATIO_BPS);
    assert_eq!(clamp_diff_region_cap(0), MIN_DIFF_REGIONS_CAP);
    assert_eq!(clamp_diff_region_cap(u32::MAX), MAX_DIFF_REGIONS_CAP);
    assert_eq!(clamp_zoom_factor_bps(0), MIN_ZOOM_FACTOR_BPS);
    assert_eq!(clamp_zoom_factor_bps(u32::MAX), MAX_ZOOM_FACTOR_BPS);

    for raw in [0_u32, 999, 1_000, 5_000, 9_000, 9_001, u32::MAX] {
        let ratios = compute_split_pane_ratios(raw);
        assert_eq!(ratios.left_bps + ratios.right_bps, SPLIT_RATIO_TOTAL_BPS);
        assert!(ratios.left_bps >= MIN_SPLIT_RATIO_BPS && ratios.left_bps <= MAX_SPLIT_RATIO_BPS);
        assert!(ratios.right_bps >= MIN_SPLIT_RATIO_BPS && ratios.right_bps <= MAX_SPLIT_RATIO_BPS);

        let cfg = build_clamped_pane_bounds(raw, raw, raw);
        assert!(validate_pane_bounds(&cfg).is_ok());
    }

    assert_eq!(clamp_visible_diff_regions(5_000, 128), 128);
    assert_eq!(clamp_visible_diff_regions(5_000, u32::MAX), 1_024);
    assert_eq!(clamp_visible_diff_regions(3, 0), 1);
    assert_eq!(clamp_visible_diff_regions(0, 10), 0);

    assert!(matches!(
        validate_pane_bounds(&DiffPaneBoundsConfig {
            split_ratios: SplitPaneRatios {
                left_bps: 500,
                right_bps: 9_500,
            },
            ..DiffPaneBoundsConfig::default()
        }),
        Err(DiffPaneBoundsError::SplitRatioOutOfRange { .. })
    ));
    assert!(matches!(
        validate_pane_bounds(&DiffPaneBoundsConfig {
            split_ratios: SplitPaneRatios {
                left_bps: 4_000,
                right_bps: 5_000,
            },
            ..DiffPaneBoundsConfig::default()
        }),
        Err(DiffPaneBoundsError::SplitRatioSumMismatch { .. })
    ));
    assert!(matches!(
        validate_pane_bounds(&DiffPaneBoundsConfig {
            max_highlighted_regions: 0,
            ..DiffPaneBoundsConfig::default()
        }),
        Err(DiffPaneBoundsError::DiffRegionCapOutOfRange { .. })
    ));
    assert!(matches!(
        validate_pane_bounds(&DiffPaneBoundsConfig {
            zoom_factor_bps: MAX_ZOOM_FACTOR_BPS + 1,
            ..DiffPaneBoundsConfig::default()
        }),
        Err(DiffPaneBoundsError::ZoomFactorOutOfRange { .. })
    ));
}

#[test]
fn snapshot_diff_a11y_audit_and_clinic_isolation() {
    let base = tree(
        "MultiplayerCommander",
        vec![
            node(
                "root",
                "Region",
                "Tabletop Root",
                "MultiplayerCommander",
                None,
            ),
            node(
                "btn_pass",
                "Button",
                "Pass Priority",
                "MultiplayerCommander",
                Some("Space"),
            ),
        ],
    );
    assert!(audit_gui_snapshot_a11y(&base).is_empty());

    let same_reordered = tree(
        "MultiplayerCommander",
        vec![
            node(
                "btn_pass",
                "Button",
                "Pass Priority",
                "MultiplayerCommander",
                Some("Space"),
            ),
            node(
                "root",
                "Region",
                "Tabletop Root",
                "MultiplayerCommander",
                None,
            ),
        ],
    );
    assert_eq!(base.tree_hash, same_reordered.tree_hash);
    assert!(diff_gui_snapshots(&base, &same_reordered).identical);

    let changed = tree(
        "MultiplayerCommander",
        vec![
            node(
                "root",
                "Region",
                "Tabletop Root",
                "MultiplayerCommander",
                None,
            ),
            node(
                "btn_pass",
                "Button",
                "Hold Priority",
                "MultiplayerCommander",
                Some("Ctrl"),
            ),
            node(
                "status",
                "Status",
                "Stack Active",
                "MultiplayerCommander",
                None,
            ),
        ],
    );
    let report = diff_gui_snapshots(&base, &changed);
    assert!(!report.identical);
    assert_ne!(report.baseline_hash, report.candidate_hash);
    assert!(report.entries.iter().any(|e| e.kind == GuiDiffKind::Added));
    assert!(
        report
            .entries
            .iter()
            .any(|e| e.kind == GuiDiffKind::Changed)
    );
    assert_eq!(bounded_diff_report_entries(&report, 1).len(), 1);

    // Accessibility audit flags missing landmark, empty label, duplicate ID, and clinic leak.
    let bad = tree(
        "StoryDuel",
        vec![
            node("dup", "Button", "   ", "StoryDuel", None),
            node("dup", "Button", "Dormant Clinic Hint", "StoryDuel", None),
        ],
    );
    let violations = audit_gui_snapshot_a11y(&bad);
    let rules: Vec<&str> = violations.iter().map(|v| v.rule.as_str()).collect();
    assert!(rules.contains(&"empty_label"));
    assert!(rules.contains(&"duplicate_node_id"));
    assert!(rules.contains(&"dormant_clinic_leak"));
    assert!(rules.contains(&"missing_landmark_role"));
}

#[test]
fn canonical_gui_diff_suite_is_deterministic_and_passes() {
    let a = run_gui_diff_suite().expect("gui diff suite a");
    let b = run_gui_diff_suite().expect("gui diff suite b");
    assert!(a.passed);
    assert!(a.guidance_matrix_distinct);
    assert_eq!(a.total_a11y_violations, 0);
    assert_eq!(a.scenarios.len(), 4);
    assert_eq!(a, b);
    assert_eq!(a.suite_hash, b.suite_hash);

    let json = serde_json::to_string(&a).expect("serialize gui diff suite");
    let decoded: GuiDiffSuiteReport =
        serde_json::from_str(&json).expect("deserialize gui diff suite");
    assert_eq!(decoded, a);
}
