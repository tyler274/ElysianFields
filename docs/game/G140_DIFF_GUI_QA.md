# G140.245: `ef-diff-gui` QA Verification

## Scope
Integration QA suite in `crates/ef-diff-gui/tests/g140_diff_gui_qa_tests.rs` exercising the public API of `ef-diff-gui` with zero source edits and zero new dependencies.

## Verified Invariants
- **Split-Pane Ratio, Region Cap, and Zoom Bounds**:
  - `clamp_split_ratio_bps`, `compute_split_pane_ratios`, `clamp_diff_region_cap`, `clamp_zoom_factor_bps`, and `build_clamped_pane_bounds` maintain complementary `10_000` bps pane sums and valid inclusive ranges across `0..=u32::MAX`.
  - `clamp_visible_diff_regions` bounds highlighted regions by both `total_entries` and clamped `region_cap`.
  - `validate_pane_bounds` fails closed on out-of-range ratios, sum mismatches, zero region cap, and out-of-range zoom.
- **Snapshot Diffing, AccessKit Audit, and Dormant-Clinic Isolation**:
  - `compute_tree_hash` and `diff_gui_snapshots` are invariant under input node ordering, detect `Added` and `Changed` deltas, and slice safely via `bounded_diff_report_entries`.
  - `audit_gui_snapshot_a11y` reports `empty_label`, `duplicate_node_id`, `dormant_clinic_leak`, and `missing_landmark_role` violations.
- **Canonical Four-Scenario Suite Determinism**:
  - `run_gui_diff_suite()` passes all 4 scenarios with `guidance_matrix_distinct == true`, zero accessibility violations, identical `suite_hash` across runs, and clean `serde_json` round-trip equality.
