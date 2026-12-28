# GPU Offscreen Bounds

Pure-integer bounds module in `ef-gpu-offscreen` (`target_dim_and_readback_bounds.rs`) enforcing WebGPU-compliant offscreen render-target dimensions, 256-byte row-pitch alignment, and checked readback byte budgets.

## Reused Crate Constants

- `DEFAULT_TARGET_DIM` aliases `harness::CANONICAL_CAPTURE_SIZE` (`512`).
- `MAX_TARGET_DIM` aliases `harness::MAX_OFFSCREEN_DIMENSION` (`2048`).

## Bounds and Helpers

- Dimension bounds (`1..=2048`): `clamp_target_dim_pure`, `validate_target_dim_pure`, `validate_target_dims_pure`.
- Bytes-per-pixel bounds (`1..=16`): `clamp_bytes_per_pixel_pure`, `validate_bytes_per_pixel_pure`.
- WebGPU row-pitch alignment (`COPY_BYTES_PER_ROW_ALIGNMENT = 256`): overflow-safe `align_row_pitch_256_checked_pure`.
- Readback byte-budget layout (`<= MAX_READBACK_BYTES = 67_108_864`): `compute_readback_layout_pure`, `compute_clamped_readback_layout_pure`, `validate_readback_layout_pure`.

## Verification Harnesses

- `kani_target_dim_and_row_pitch_256_alignment_bounds`
- `kani_checked_readback_byte_budget_bounds`
