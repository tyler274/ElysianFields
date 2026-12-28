# G140 GPU Pathtrace Tabletop QA

Pure-CPU and configuration contract QA for `crates/ef-gpu-pathtrace-tabletop`,
implemented in
`crates/ef-gpu-pathtrace-tabletop/tests/g140_gpu_pathtrace_tabletop_qa_tests.rs`.
No live GPU hardware is initialized in these tests.

## Scope

1. **ReSTIR M-cap, ray-bounce depth, and VRAM tile-buffer bounds**:
   - Exercises `clamp_restir_m_cap`, `clamp_restir_m`,
     `RestirTemporalState::accumulate_temporal`, `clamp_ray_bounces`, and
     `align_up_checked_u64` across zero and `u32::MAX` / `u64::MAX` boundaries.
   - Verifies `checked_tile_buffer_bytes` alignment, `MAX_VRAM_TILE_BUFFER_BYTES`
     ceiling, and fail-closed errors for zero/oversized dimensions, invalid
     bytes-per-pixel, zero layers, and exceeded budgets.
2. **Capture dimensions and workgroup dispatch sizing**:
   - Confirms `validate_capture_dims` accepts `1..=MAX_PATHTRACE_DIMENSION` and
     rejects `0` and oversized axes, and verifies `workgroup_dispatch_2d`
     ceiling math.
3. **Deterministic CPU fallback and Scene 11 denoising policy contracts**:
   - Runs `run_gpu_pathtrace_tabletop_showcase_with_mode` under
     `GpuInitMode::ForceCpuFallback` twice and confirms identical
     `report_digest`, `skipped_no_adapter == true`, `0` NaN pixels, `0` leaked
     bytes, and `all_passed == true`.
   - Verifies deterministic `build_scene11_inputs` covering all 8 semantic
     classes and confirms `run_scene11_dlss5_neural_pt` under CPU fallback
     enforces `forbid_spatial_radius_halving`, monotonic style-lock blend,
     zero NaN/Inf outputs, zero leaked bytes, and PSNR >= `SCENE11_MIN_PSNR_DB`.
