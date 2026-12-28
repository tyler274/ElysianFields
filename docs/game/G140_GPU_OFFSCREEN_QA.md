# G140.42 GPU Offscreen Scene Config, VRAM Budget, and PSNR Contract QA

Pure-CPU integration QA suite in `crates/ef-gpu-offscreen/tests/g140_gpu_offscreen_qa_tests.rs` exercising offscreen dimensions, WebGPU alignment, staging arena leaks, PSNR/SSIM optical fallback thresholds, and VRAM preset calibration without initializing live GPU hardware (`#![forbid(unsafe_code)]`).

## Covered Flows

1. **Dimensions, 256B row-pitch alignment, and staging arena** (`offscreen_dimension_alignment_and_staging_arena_contracts`): validates zero/oversize rejection in `validate_dimensions`, `allocate_staging_arena` zero initial live bytes, overflow-safe `align_row_pitch_256_checked_pure`, `compute_readback_layout_pure` / `compute_clamped_readback_layout_pure` budget capping at `MAX_READBACK_BYTES`, and `WebGpuContract::canonical()`.
2. **CPU fallback optical suite PSNR & zero-leak contracts** (`cpu_fallback_optical_suite_meets_psnr_and_zero_leak_contracts`): runs `try_run_cpu_fallback_suite(64, 64)` asserting finite PSNR/SSIM meeting thresholds and zero arena leaks across all 4 canonical scenes, plus deterministic zero-leak `execute_scene16_cpu_fallback(32, 32)`.
3. **VRAM calibration monotonicity** (`scene14_vram_calibration_cpu_fallback_is_monotonic_and_zero_leak`): runs `execute_scene14_cpu_fallback()` verifying all 5 quality presets show non-decreasing estimated VRAM, finite calibration ratios, `passed == true`, and zero leaked bytes.
