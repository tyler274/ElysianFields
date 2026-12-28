# G141 GPU Golden & Diff Render QA (`DAB-2971`)

Pure-offline QA verification for `crates/ef-gpu-golden` and
`crates/ef-diff-render` (test + doc only; zero runtime or `Cargo.*` edits).

## Test Coverage Added

- `crates/ef-gpu-golden/tests/g141_gpu_golden_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `empty_backends_zero_resolution_and_tampered_png_oid_fail_closed`: rejects `resolution == 0`, empty `backends: &[]`, and single-byte tampered golden PNG (`GoldenIntegrityMismatch`).
  - `golden_rect_x_overflow_square_dims_and_monotonic_psnr_ratchet`: rejects `GoldenImageDimensions::square(0)` and `MAX_GOLDEN_IMAGE_DIM + 1`, `GoldenRect` `x` overflow and right-edge out-of-bounds, and verifies monotonic `ratchet_psnr_floor_cdb` equality/regression behavior.
  - `clean_verify_passes_without_heatmaps_and_empty_gitattributes_fails_lfs_gate`: verifies clean baseline (`psnr_db == 100.0`, `ssim == 1.0`, `nan_or_inf_count == 0`, `heatmap_path == None`), empty `.gitattributes` failing the LFS gate, and perturbation emitting regression heatmaps.
- `crates/ef-diff-render/tests/g141_diff_render_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `identical_frames_cap_psnr_and_unbounded_min_ssim_observation`: confirms zero-error identical frame metrics (`psnr_db == 100.0`, `ssim == 1.0`, equal frame hashes) and verifies `RenderDiffThreshold::validate()` rejects `min_ssim` outside `[-1.0, 1.0]`.
  - `hdr_inf_pixels_fail_closed_and_dimension_mismatch_rejected`: verifies `DimensionMismatch`, HDR `INFINITY`/`NEG_INFINITY` failing closed with `nan_or_inf_count == 2`, `FrameDimensionMismatch`, and `ErrorBudgetExceeded` (`2_500` bps vs `0`).
  - `heatmap_png_determinism_sensitivity_and_color_math_invariants`: verifies PNG signature, determinism, single-channel sensitivity, `srgb_to_linear`/`linear_to_srgb` endpoint round-trips, and `oklab_delta_e` symmetry/identity.

## Real Non-Blocking Observations

1. **Resolved -- `min_ssim` Range Enforced**: `crates/ef-diff-render/src/metrics.rs::RenderDiffThreshold::validate` now enforces `(-1.0..=1.0).contains(&self.min_ssim)`.
2. `crates/ef-gpu-golden/src/ratchet.rs` maintains local `fnv1a_update`, `crc32_ieee`, and `adler32` helpers.

## Verified Offline Gates

- `cargo fmt -p ef-gpu-golden -p ef-diff-render -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-gpu-golden -p ef-diff-render --all-targets -- -D warnings`: PASS (0 warnings, 2.86s)
- `cargo test -j 2 --offline --locked -p ef-gpu-golden -p ef-diff-render --lib --tests`: PASS (`37/37`)
  - `ef-gpu-golden`: `18/18` (`lib` 2, `g140_gpu_golden_audit_tests` 2, `g140_gpu_golden_qa_tests` 3, `g141_gpu_golden_qa` 3, `golden_psnr_threshold_and_rect_bounds_tests` 2, `gpu_golden` 6)
  - `ef-diff-render`: `19/19` (`lib` 0, `diff_pixel_tolerance_and_psnr_bounds_tests` 3, `diff_render` 7, `g140_diff_render_audit_tests` 3, `g140_diff_render_qa_tests` 3, `g141_diff_render_qa` 3)
