//! Integration tests for `ef-diff-gui` split-pane ratios, region caps, and zoom bounds.

use ef_diff_gui::{
    DEFAULT_DIFF_REGIONS_CAP, DEFAULT_SPLIT_RATIO_BPS, DEFAULT_ZOOM_FACTOR_BPS,
    DiffPaneBoundsConfig, DiffPaneBoundsError, GuiDiffEntry, GuiDiffKind, GuiDiffReport,
    MAX_DIFF_REGIONS_CAP, MAX_SPLIT_RATIO_BPS, MAX_ZOOM_FACTOR_BPS, MIN_DIFF_REGIONS_CAP,
    MIN_SPLIT_RATIO_BPS, MIN_ZOOM_FACTOR_BPS, SPLIT_RATIO_TOTAL_BPS, SplitPaneRatios,
    bounded_diff_report_entries, build_clamped_pane_bounds, clamp_diff_region_cap,
    clamp_split_ratio_bps, clamp_visible_diff_regions, clamp_zoom_factor_bps,
    compute_split_pane_ratios, validate_pane_bounds,
};

#[test]
fn clamping_preserves_complementary_ratios_region_caps_and_zoom_bounds() {
    let default_cfg = DiffPaneBoundsConfig::default();
    assert_eq!(default_cfg.split_ratios.left_bps, DEFAULT_SPLIT_RATIO_BPS);
    assert_eq!(default_cfg.split_ratios.right_bps, DEFAULT_SPLIT_RATIO_BPS);
    assert_eq!(
        default_cfg.max_highlighted_regions,
        DEFAULT_DIFF_REGIONS_CAP
    );
    assert_eq!(default_cfg.zoom_factor_bps, DEFAULT_ZOOM_FACTOR_BPS);
    assert!(validate_pane_bounds(&default_cfg).is_ok());

    assert_eq!(clamp_split_ratio_bps(0), MIN_SPLIT_RATIO_BPS);
    assert_eq!(clamp_split_ratio_bps(u32::MAX), MAX_SPLIT_RATIO_BPS);
    assert_eq!(clamp_diff_region_cap(0), MIN_DIFF_REGIONS_CAP);
    assert_eq!(clamp_diff_region_cap(u32::MAX), MAX_DIFF_REGIONS_CAP);
    assert_eq!(clamp_zoom_factor_bps(0), MIN_ZOOM_FACTOR_BPS);
    assert_eq!(clamp_zoom_factor_bps(u32::MAX), MAX_ZOOM_FACTOR_BPS);

    for raw_left in [0, 500, 1_000, 3_333, 5_000, 8_999, 9_000, 9_999, u32::MAX] {
        let ratios = compute_split_pane_ratios(raw_left);
        assert!(ratios.left_bps >= MIN_SPLIT_RATIO_BPS);
        assert!(ratios.left_bps <= MAX_SPLIT_RATIO_BPS);
        assert!(ratios.right_bps >= MIN_SPLIT_RATIO_BPS);
        assert!(ratios.right_bps <= MAX_SPLIT_RATIO_BPS);
        assert_eq!(ratios.left_bps + ratios.right_bps, SPLIT_RATIO_TOTAL_BPS);
    }

    let clamped = build_clamped_pane_bounds(99_999, 99_999, 100);
    assert_eq!(clamped.split_ratios.left_bps, MAX_SPLIT_RATIO_BPS);
    assert_eq!(clamped.split_ratios.right_bps, MIN_SPLIT_RATIO_BPS);
    assert_eq!(clamped.max_highlighted_regions, MAX_DIFF_REGIONS_CAP);
    assert_eq!(clamped.zoom_factor_bps, MIN_ZOOM_FACTOR_BPS);
    assert!(validate_pane_bounds(&clamped).is_ok());

    assert_eq!(clamp_visible_diff_regions(0, 0), 0);
    assert_eq!(clamp_visible_diff_regions(5, 0), 1);
    assert_eq!(clamp_visible_diff_regions(5_000, u32::MAX), 1_024);
    assert_eq!(clamp_visible_diff_regions(42, 128), 42);

    let entries: Vec<GuiDiffEntry> = (0..5)
        .map(|i| GuiDiffEntry {
            node_id: format!("node.{i}"),
            field: "label".to_owned(),
            kind: GuiDiffKind::Changed,
            before: Some("a".to_owned()),
            after: Some("b".to_owned()),
        })
        .collect();
    let report = GuiDiffReport {
        identical: false,
        entries,
        baseline_hash: 1,
        candidate_hash: 2,
    };
    assert_eq!(bounded_diff_report_entries(&report, 0).len(), 1);
    assert_eq!(bounded_diff_report_entries(&report, 3).len(), 3);
    assert_eq!(bounded_diff_report_entries(&report, 50).len(), 5);
}

#[test]
fn validate_pane_bounds_fails_closed_on_invalid_configs() {
    let bad_left = DiffPaneBoundsConfig {
        split_ratios: SplitPaneRatios {
            left_bps: MIN_SPLIT_RATIO_BPS - 1,
            right_bps: SPLIT_RATIO_TOTAL_BPS - (MIN_SPLIT_RATIO_BPS - 1),
        },
        ..DiffPaneBoundsConfig::default()
    };
    assert_eq!(
        validate_pane_bounds(&bad_left),
        Err(DiffPaneBoundsError::SplitRatioOutOfRange {
            requested_bps: MIN_SPLIT_RATIO_BPS - 1,
            min_bps: MIN_SPLIT_RATIO_BPS,
            max_bps: MAX_SPLIT_RATIO_BPS,
        })
    );

    let bad_right = DiffPaneBoundsConfig {
        split_ratios: SplitPaneRatios {
            left_bps: 5_000,
            right_bps: MAX_SPLIT_RATIO_BPS + 1,
        },
        ..DiffPaneBoundsConfig::default()
    };
    assert_eq!(
        validate_pane_bounds(&bad_right),
        Err(DiffPaneBoundsError::SplitRatioOutOfRange {
            requested_bps: MAX_SPLIT_RATIO_BPS + 1,
            min_bps: MIN_SPLIT_RATIO_BPS,
            max_bps: MAX_SPLIT_RATIO_BPS,
        })
    );

    let bad_sum = DiffPaneBoundsConfig {
        split_ratios: SplitPaneRatios {
            left_bps: 4_000,
            right_bps: 4_000,
        },
        ..DiffPaneBoundsConfig::default()
    };
    assert_eq!(
        validate_pane_bounds(&bad_sum),
        Err(DiffPaneBoundsError::SplitRatioSumMismatch {
            left_bps: 4_000,
            right_bps: 4_000,
            expected_total_bps: SPLIT_RATIO_TOTAL_BPS,
        })
    );

    let bad_cap = DiffPaneBoundsConfig {
        max_highlighted_regions: MAX_DIFF_REGIONS_CAP + 1,
        ..DiffPaneBoundsConfig::default()
    };
    assert_eq!(
        validate_pane_bounds(&bad_cap),
        Err(DiffPaneBoundsError::DiffRegionCapOutOfRange {
            requested: MAX_DIFF_REGIONS_CAP + 1,
            min: MIN_DIFF_REGIONS_CAP,
            max: MAX_DIFF_REGIONS_CAP,
        })
    );

    let bad_zoom = DiffPaneBoundsConfig {
        zoom_factor_bps: MAX_ZOOM_FACTOR_BPS + 1,
        ..DiffPaneBoundsConfig::default()
    };
    assert_eq!(
        validate_pane_bounds(&bad_zoom),
        Err(DiffPaneBoundsError::ZoomFactorOutOfRange {
            requested_bps: MAX_ZOOM_FACTOR_BPS + 1,
            min_bps: MIN_ZOOM_FACTOR_BPS,
            max_bps: MAX_ZOOM_FACTOR_BPS,
        })
    );
}
