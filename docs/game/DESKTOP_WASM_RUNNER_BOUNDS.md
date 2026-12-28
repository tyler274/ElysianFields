# `ef-desktop-wasm-runner` Canvas and Frame-Step Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-desktop-wasm-runner/src/canvas_and_frame_step_bounds.rs`.

## Reused Crate Definitions

- `crate::profile::{DEFAULT_DESKTOP_HEIGHT, DEFAULT_DESKTOP_WIDTH, WindowResolution}`

## Guarantees

1. **Canvas Dimension Clamping**: `clamp_canvas_dim` clamps width and height into
   `[1, 8_192]`. `compute_canvas_metrics_clamped` computes exact `u64` pixel counts
   bounded by `8_192 * 8_192`.
2. **DPR Scaling Basis-Point Bounds**: `clamp_dpr_scale_bps` clamps DPR scale into
   `[5_000, 40_000]` bps (`0.50x..=4.00x`, default `10_000`).
   `scale_canvas_dim_by_dpr_clamped` keeps scaled physical output within `[1, 8_192]`.
3. **Frame-Step Budget Clamping**: `clamp_frame_step_us` clamps step budgets into
   `[1_000, 100_000]` us (default `16_667`). `validate_canvas_and_step_params` fails
   closed on out-of-range inputs.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`DESKTOP_WASM_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_canvas_dim_and_dpr_scaling_bounds`
- `kani_frame_step_budget_clamping_and_validation`
