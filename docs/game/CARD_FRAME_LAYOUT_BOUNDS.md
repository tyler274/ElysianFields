# Card Frame Layout & Oracle Text-Fit Bounds

`ef-card-renderer-core::card_frame_layout_and_text_fit_bounds` provides reusable normalized basis-point (`0..=10_000`) layout boxes, strict non-overlap checks, and dynamic integer font-size step-down bounds reusing `RectBps`, `BPS_SCALE`, and `fnv1a_64`.

## Guarantees

- **Non-Overlapping Canonical Frame Boxes**: `canonical_card_frame_boxes` defines `title`, `art`, `typeline`, `oracle`, and `pt_box` inside `0..=10_000` bps with zero overlap across all 10 slot pairs. `validate_frame_boxes_non_overlapping` rejects empty, out-of-bounds, and overlapping rectangles.
- **Dynamic Oracle Font Step-Down Floor**: `select_oracle_font_tenths_pt_pure` steps down from `110` (`11.0 pt`) to floor `65` (`6.5 pt`) in steps of `5` (`0.5 pt`) using pure-integer capacity scaling (`estimate_oracle_capacity_chars_pure`).
- **Deterministic Layout Digest**: `compute_frame_layout_report` reuses `ef_core::digest::fnv1a_64` (zero new local hash helpers).

## Formal Proof Harnesses

- `kani_rects_overlap_symmetric_and_disjoint_canonical`: proves overlap symmetry and canonical frame box validity/disjointness.
- `kani_oracle_font_step_down_bounded_and_monotonic`: proves `[65, 110]` range, step-5 alignment, and monotonicity in text length.
