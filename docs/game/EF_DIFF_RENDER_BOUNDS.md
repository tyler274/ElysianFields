# Differential Render Pixel Tolerance & Error Budget Bounds

Module: `ef_diff_render::diff_pixel_tolerance_and_psnr_bounds`

## Invariants

1. **Pixel-delta tolerance clamping (`0..=255`)**:
   - `clamp_pixel_delta_tolerance_pure` clamps any `u16` tolerance request into `0..=cap`, guaranteeing bounded `0..=255` 8-bit channel semantics.
   - `tolerance_from_threshold` reads `outlier_channel_delta` directly from `RenderDiffThreshold`.
   - `rgba_max_channel_delta_pure` computes symmetric, overflow-free per-pixel RGBA delta using integer `abs_diff`.
2. **Mismatch pixel-count conservation**:
   - `checked_pixel_total_pure` guards `width * height` inside `1..=MAX_FRAME_PIXELS` (`64_000_000`).
   - `validate_pixel_conservation_pure` and `PixelDiffSummary::is_conserved` enforce `mismatch + matching == total_pixels` with checked `u64` addition.
3. **Overflow-safe error-budget basis points (`0..=10_000`)**:
   - `error_budget_bps_pure` uses `u128` intermediate arithmetic, returns `0` when `total_pixels == 0`, and clamps ratios into `0..=BPS_SCALE`.
   - `validate_error_budget_pure` fails closed with `PixelBoundsError::ErrorBudgetExceeded` whenever `error_bps` exceeds `min(max_budget_bps, BPS_SCALE)`.

## Verification

- Integration tests cover tolerance clamping, `u64::MAX` overflow safety, and live `RgbaFrame` evaluation.
- `DIFF_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify tolerance clamping/symmetry and pixel conservation/basis-point clamping.
- The module enforces `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
