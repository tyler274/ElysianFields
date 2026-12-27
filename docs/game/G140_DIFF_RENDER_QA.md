# G140 QA Report: `ef-diff-render`

## Scope
Added offline QA integration tests in `crates/ef-diff-render/tests/g140_diff_render_qa_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering frame/HDR validation, color sanitization, differential metric error axes, pure-integer pixel bounds, canonical scene parameter guards, and suite determinism. Also fixed one real allocation-overflow panic discovered in `crates/ef-diff-render/src/image_buffer.rs`. Zero `Cargo.toml`/`Cargo.lock` edits.

## Bug Fix
- `crates/ef-diff-render/src/image_buffer.rs` (`checked_pixel_count`): enforced `(count as u64) <= MAX_FRAME_PIXELS` (reusing `diff_pixel_tolerance_and_psnr_bounds::MAX_FRAME_PIXELS = 64_000_000`). Previously, on 64-bit targets, `RgbaFrame::filled(u32::MAX, u32::MAX, ...)` passed `checked_mul` and panicked inside `vec![rgba; len]` with `capacity overflow` instead of returning `Err(DiffRenderError::InvalidBuffer)`.

## Test Coverage
1. `frame_buffer_bounds_color_sanitization_and_hash_sensitivity`
   - Rejects zero, overflowing/oversized (`u32::MAX x u32::MAX`), and mismatched `RgbaFrame` buffer dimensions without panicking.
   - Verifies row-major `RgbaFrame::get` bounds and `fnv1a_frame_hash` sensitivity to dimension swaps (`2x4` vs `4x2`) and single-byte mutation.
   - Confirms `linear_to_srgb`, `srgb_to_oklab`, and `RgbaF32Frame::max_channel` handle `NaN`, `Inf`, `-Inf`, and out-of-range inputs cleanly.
2. `metric_thresholds_hdr_mismatch_1x1_and_pixel_bounds`
   - Rejects non-finite and out-of-range `RenderDiffThreshold` fields.
   - Verifies HDR `DimensionMismatch` handling in `compare_frames` and `DimensionMismatch` in `render_diff_heatmap_png`.
   - Exercises `1x1` black-vs-white comparison verifying all 5 failure reasons trigger cleanly without panicking in windowed SSIM or Sobel edge filters.
   - Covers `evaluate_frame_pixel_bounds` (`InvalidPixelBufferLength`, tolerance `0` vs `255`), `checked_pixel_total_pure` overflow/limit checks, `validate_pixel_conservation_pure`, `error_budget_bps_pure` floor rounding, and `validate_error_budget_pure` clamping above `BPS_SCALE`.
3. `canonical_scene_and_suite_guards_and_hash_determinism`
   - Rejects out-of-range resolutions (`0`, `1025`) in both `render_canonical_scene` and `run_render_diff_suite`, and invalid perturbations (`NaN`, `Inf`, negative).
   - Verifies repeatable `8x8` suite execution and distinct `suite_hash` across resolutions (`8x8` vs `12x12`).
