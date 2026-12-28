# `ef-targeting-arrow-ux` Bezier and Arrow Cap Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-targeting-arrow-ux/src/bezier_and_arrow_cap_bounds.rs`.

## Reused Crate Definitions

- `crate::types::Point2i` for viewport-clamped control points

## Guarantees

1. **Bezier Control-Point Viewport Clamping**: `ArrowViewportBounds::new` clamps bounds
   into `[-4_096, 8_192]` and rejects inverted axes.
   `BezierControlPoints::clamp_to_viewport` keeps all four control points inclusively
   inside the viewport and is idempotent.
2. **Segment Tessellation Clamping**: `clamp_bezier_segments` clamps segment counts
   into `[2, 128]` (default `16`).
3. **Concurrent Arrow Cap Bounds**: `clamp_max_active_arrows` clamps caps into
   `[1, 128]` (default `32`). `ActiveArrowPoolState` enforces `0 <= active <= cap`
   fail-closed on acquire and release.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`TARGETING_ARROW_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_bezier_control_points_clamp_within_viewport`
- `kani_segment_tessellation_and_arrow_cap_bounds`
