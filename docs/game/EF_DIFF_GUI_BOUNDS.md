# `ef-diff-gui` Split-Pane Ratio, Region-Cap, and Zoom Bounds

Pure-integer, `wasm32`-clean layout bounds for the headless Bevy GUI differential viewer in `crates/ef-diff-gui/src/diff_pane_and_region_bounds.rs`.

## Invariants

- **Split-pane ratio basis points**: `MIN_SPLIT_RATIO_BPS` (`1_000`) to `MAX_SPLIT_RATIO_BPS` (`9_000`), default `5_000`, with complementary conservation `left_bps + right_bps == SPLIT_RATIO_TOTAL_BPS` (`10_000`).
- **Highlighted diff-region cap**: `MIN_DIFF_REGIONS_CAP` (`1`) to `MAX_DIFF_REGIONS_CAP` (`1_024`), default `128`. `bounded_diff_report_entries` slices `GuiDiffReport.entries` without copying or unbounded allocation.
- **Viewport zoom factor**: `MIN_ZOOM_FACTOR_BPS` (`2_500`, 25%) to `MAX_ZOOM_FACTOR_BPS` (`40_000`, 400%), default `10_000` (100%).
- **Fail-closed validation**: `validate_pane_bounds` rejects out-of-range ratios, non-complementary sums, out-of-range region caps, and out-of-range zoom factors with typed `DiffPaneBoundsError` values.
- **Unsafe ban**: `#![forbid(unsafe_code)]` enabled at the crate root of `ef-diff-gui`.

## Verification Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses live in `diff_pane_and_region_bounds::kani_proofs`:

1. `kani_split_pane_ratios_bounded_and_complementary`: proves arbitrary inputs clamp into `[1_000, 9_000]` on both panes and sum to `10_000`.
2. `kani_region_cap_and_zoom_bounds_valid`: proves `build_clamped_pane_bounds` always passes `validate_pane_bounds` and `clamp_visible_diff_regions` never exceeds `total_entries` or `MAX_DIFF_REGIONS_CAP`.
