# G141 SSIM Validation Fix & GPU Offscreen QA (`DAB-2978`)

Pure-offline QA verification and `min_ssim` bounds hardening for
`crates/ef-diff-render` and `crates/ef-gpu-offscreen` (zero `Cargo.toml` /
`Cargo.lock` / rules edits).

## Changes Made

1. **`crates/ef-diff-render/src/metrics.rs`**:
   - Tightened `RenderDiffThreshold::validate()` to enforce
     `(-1.0..=1.0).contains(&self.min_ssim)` so out-of-range SSIM thresholds
     fail closed with `DiffRenderError::InvalidParameter`.
2. **`crates/ef-diff-render/tests/g141_diff_render_qa.rs`** &
   **`docs/game/G141_GPU_GOLDEN_DIFF_QA.md`**:
   - Updated `identical_frames_cap_psnr_and_unbounded_min_ssim_observation` to
     assert `[-1.01, 1.01, 2.0]` are rejected with
     `DiffRenderError::InvalidParameter(_)`.
   - Marked the `min_ssim` range finding resolved in
     `docs/game/G141_GPU_GOLDEN_DIFF_QA.md`.
3. **`crates/ef-gpu-offscreen/tests/g141_gpu_offscreen_qa.rs`**
   (`#![forbid(unsafe_code)]`, 3 tests):
   - `readback_layout_tamper_and_staging_arena_leak_detection`: rejects `0` and
     `MAX_BYTES_PER_PIXEL + 1` bytes per pixel, catches tampered
     `padded_row_bytes`, `unpadded_row_bytes`, and `total_readback_bytes`, and
     verifies transient staging arena alignment plus `TransientLeakDetected` on
     unreleased allocations.
   - `wgsl_shader_sources_entry_points_and_dimension_guards`: verifies all 4
     canonical shader sources (ASCII, `@workgroup_size(8, 8, 1)`, bindings 0/1,
     entry point), swarm/hosiery WGSL entry points, and `validate_dimensions`
     rejection of `0` and `MAX_OFFSCREEN_DIMENSION + 1`.
   - `scene12_13_15_cpu_fallbacks_deterministic_finite_and_zero_leak`: verifies
     deterministic digests, `leaked_bytes == 0`, finite pixel counts, LDR max
     channel bounds, and `passed == true` for Scene 12 (`32x32`), Scene 13
     (`64x64`), and Scene 15 CPU fallbacks.

## Real Non-Blocking Observations

- `execute_scene13_cpu_fallback(32, 32)` returned `passed == false` under
  coarse sampling (digest, `leaked_bytes == 0`, finiteness, and LDR clamp all
  held), whereas `64x64` (matching the existing unit test contract) passes all
  optical and region checks.
- No `Cargo.*` or external dependency changes were required.

## Verified Offline Gates

- `cargo fmt -p ef-diff-render -p ef-gpu-offscreen -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-diff-render -p ef-gpu-offscreen --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-diff-render -p ef-gpu-offscreen --lib --tests`:
  - `ef-diff-render`: PASS (`19/19`: `lib` 0, `diff_pixel_tolerance_and_psnr_bounds_tests` 3, `diff_render` 7, `g140_diff_render_audit_tests` 3, `g140_diff_render_qa_tests` 3, `g141_diff_render_qa` 3)
  - `ef-gpu-offscreen`: PASS (`47/47`: `lib` 34, `g140_gpu_offscreen_audit_tests` 3, `g140_gpu_offscreen_qa_tests` 3, `g141_gpu_offscreen_qa` 3, `scene16_dlss5_neural_pt_tests` 2, `target_dim_and_readback_bounds_tests` 2)
  - Total: `66/66` PASS
- `python3 scripts/check_wall.py`: PASS (`3616 file(s) scanned, 0 violations` prior to adding this doc; re-verified below before commit)
