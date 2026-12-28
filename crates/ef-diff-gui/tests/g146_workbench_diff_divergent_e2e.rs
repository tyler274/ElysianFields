//! G146.54 E2E QA suite for `ef-diff-gui`:
//! - A11y audit blocks control/C1/invisible/bidi-obfuscated restricted labels
//! - Split-pane ratios, region caps, and zoom bounds stay conserved under extremes

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_diff_gui::{
    GuiNodeSnapshot, GuiTreeSnapshot, MAX_DIFF_REGIONS_CAP, MAX_ZOOM_FACTOR_BPS,
    SPLIT_RATIO_TOTAL_BPS, audit_gui_snapshot_a11y, build_clamped_pane_bounds,
    validate_pane_bounds,
};

#[test]
fn gui_a11y_blocks_control_bidi_and_pane_bounds_stay_conserved() {
    let mut roles = BTreeMap::new();
    roles.insert("Region".to_owned(), 1);
    let snap = GuiTreeSnapshot {
        frame_index: 0,
        active_mode: "MatchTable".to_owned(),
        guidance_level: "Standard".to_owned(),
        accesskit_role_counts: roles,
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
                node_id: "leak".to_owned(),
                role: "Button".to_owned(),
                label: "dormant\0\u{0085}\u{200b}\u{202e}_clinic".to_owned(),
                mode_state: "MatchTable".to_owned(),
                focusable: true,
                tooltip_text: None,
            },
        ],
        tree_hash: 0,
    };
    let violations = audit_gui_snapshot_a11y(&snap);
    assert!(violations.iter().any(|v| v.rule == "dormant_clinic_leak"));

    let high = build_clamped_pane_bounds(u32::MAX, u32::MAX, u32::MAX);
    assert_eq!(
        high.split_ratios.left_bps + high.split_ratios.right_bps,
        SPLIT_RATIO_TOTAL_BPS
    );
    assert_eq!(high.max_highlighted_regions, MAX_DIFF_REGIONS_CAP);
    assert_eq!(high.zoom_factor_bps, MAX_ZOOM_FACTOR_BPS);
    assert!(validate_pane_bounds(&high).is_ok());
}
