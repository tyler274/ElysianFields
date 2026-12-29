#![forbid(unsafe_code)]
//! Audit QA tests for `ef-diff-gui` control/bidi/invisible leak detection
//! and split-pane/region/zoom bounds invariants.

use std::collections::BTreeMap;

use ef_diff_gui::{
    DiffPaneBoundsConfig, DiffPaneBoundsError, GuiNodeSnapshot, GuiTreeSnapshot,
    MAX_DIFF_REGIONS_CAP, MAX_SPLIT_RATIO_BPS, MAX_ZOOM_FACTOR_BPS, MIN_DIFF_REGIONS_CAP,
    MIN_SPLIT_RATIO_BPS, MIN_ZOOM_FACTOR_BPS, SPLIT_RATIO_TOTAL_BPS, audit_gui_snapshot_a11y,
    build_clamped_pane_bounds, clamp_visible_diff_regions, validate_pane_bounds,
};

#[test]
fn a11y_audit_blocks_control_and_bidi_obfuscated_clinic_leaks() {
    let mut role_counts = BTreeMap::new();
    role_counts.insert("Region".to_owned(), 1);
    let snap = GuiTreeSnapshot {
        frame_index: 0,
        active_mode: "MatchTable".to_owned(),
        guidance_level: "Standard".to_owned(),
        accesskit_role_counts: role_counts,
        nodes: vec![
            GuiNodeSnapshot {
                node_id: "root".to_owned(),
                role: "Region".to_owned(),
                label: "Main Table".to_owned(),
                mode_state: "MatchTable".to_owned(),
                focusable: false,
                tooltip_text: None,
            },
            GuiNodeSnapshot {
                node_id: "btn-hidden".to_owned(),
                role: "Button".to_owned(),
                label: "dormant\0\u{200B}\u{0085}_\u{202E}clinic".to_owned(),
                mode_state: "MatchTable".to_owned(),
                focusable: true,
                tooltip_text: None,
            },
        ],
        tree_hash: 0,
    };
    let violations = audit_gui_snapshot_a11y(&snap);
    assert!(
        violations.iter().any(|v| v.rule == "dormant_clinic_leak"),
        "expected dormant_clinic_leak for control+bidi obfuscated label, got {violations:?}"
    );
}

#[test]
fn diff_pane_ratios_region_caps_and_zoom_bounds_hold() {
    let low = build_clamped_pane_bounds(0, 0, 0);
    assert_eq!(low.split_ratios.left_bps, MIN_SPLIT_RATIO_BPS);
    assert_eq!(low.split_ratios.right_bps, MAX_SPLIT_RATIO_BPS);
    assert_eq!(
        low.split_ratios.left_bps + low.split_ratios.right_bps,
        SPLIT_RATIO_TOTAL_BPS
    );
    assert_eq!(low.max_highlighted_regions, MIN_DIFF_REGIONS_CAP);
    assert_eq!(low.zoom_factor_bps, MIN_ZOOM_FACTOR_BPS);
    assert!(validate_pane_bounds(&low).is_ok());

    let high = build_clamped_pane_bounds(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(high.max_highlighted_regions, MAX_DIFF_REGIONS_CAP);
    assert_eq!(high.zoom_factor_bps, MAX_ZOOM_FACTOR_BPS);
    assert_eq!(
        clamp_visible_diff_regions(usize::MAX, u32::MAX),
        MAX_DIFF_REGIONS_CAP as usize
    );

    let mut bad = DiffPaneBoundsConfig::default();
    bad.split_ratios.right_bps += 1;
    assert!(matches!(
        validate_pane_bounds(&bad),
        Err(DiffPaneBoundsError::SplitRatioSumMismatch { .. })
    ));
}
