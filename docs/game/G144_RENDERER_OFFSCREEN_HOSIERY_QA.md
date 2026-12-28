# G144 Renderer, Offscreen, and Hosiery QA (`DAB-3096`)

Scope: `[G144.5]` audit and regression coverage across `ef-bevy-renderer`,
`ef-gpu-offscreen`, and `bevy-wesl-hosiery`. Zero `Cargo.toml`, `Cargo.lock`, or
rules files modified.

## Findings & Fixes

1. **`crates/bevy-wesl-hosiery/src/hosiery_material.rs` (2 non-finite leaks fixed)**
   - Added `sanitize_rgb` helper mapping `NaN`/`+/-Inf` RGB channels to `0.0`
     while leaving finite values bit-exact.
   - `evaluate_wetness_albedo`: previously sanitized `base_albedo` only when
     `wet_cloth_enabled == true`, leaking raw `NaN`/`+/-Inf` when
     `wet_cloth_enabled == false`. Now sanitizes both branches uniformly.
   - `evaluate_skindentation_profile`: now sanitizes `base_skin_rgb` and
     `blood_sss_rgb` prior to `mix_rgb` so `sss_tint` stays finite for all inputs.
2. **`crates/ef-bevy-renderer`**: audited `graph.rs`, `extraction.rs`,
   `neural_frontier.rs`, `profiler.rs`, `restir.rs`, `plugin.rs`,
   `swarm_compute.rs`, and `upscaler.rs`. No production bugs found.
3. **`crates/ef-gpu-offscreen`**: audited `harness.rs`,
   `target_dim_and_readback_bounds.rs`, `wesl_common.rs`, `scene6_hosiery.rs`,
   `scene14_vram_calibration.rs`, `scene15_gpu_compute.rs`, and
   `scene16_dlss5_neural_pt.rs`. No production bugs found.

## Regression Suites Added (`#![forbid(unsafe_code)]`)

- `crates/ef-bevy-renderer/tests/g144_bevy_renderer_qa.rs` (3 tests):
  - `ReconnectionMode`, `RestirPtEnhancedConfig` / `DecorrelationConfig`
    non-finite guards and `clamp_jacobian` fail-closed behavior.
  - `NeuralFrontierRenderConfig` validation, workgroup dispatch bounds clamping,
    and `NeuralFrontierRenderState::from_config` fallback on invalid config.
  - `DoubleBufferedExtractor` zero-capacity-growth swaps, `build_camera_view_proj`
    non-finite sanitization, and `batch_process_swarm_instances` determinism and
    `SwarmComputeTelemetry` conservation.
- `crates/ef-gpu-offscreen/tests/g144_gpu_offscreen_qa.rs` (3 tests):
  - All 7 `GpuVramTier::ALL` tiers (`2048..=24576` MiB), 1-to-1
    `HardwarePreset` parity, mobile/WebGPU neural PT clamping, and `u32::MAX`
    extra-cache saturation without overflow.
  - Deterministic zero-leak CPU fallbacks for Scene 14 (5 presets, monotonic,
    zero restarts, ratio in `[0.95, 1.05]`) and Scene 16 (all 8 semantic classes,
    `0` NaN/Inf, parity tolerance).
  - Pure-integer 256-byte row-pitch alignment and `MAX_READBACK_BYTES` boundary
    checks including `u64::MAX` overflow and `u32::MAX` clamping.
- `crates/bevy-wesl-hosiery/tests/g144_wesl_hosiery_qa.rs` (3 tests):
  - Exhaustive `NaN`/`+/-Inf` sanitization across all hosiery CPU evaluators
    (including dry-mode wetness and skindentation `sss_tint` regressions).
  - Exhaustive `NaN`/`+/-Inf` safety across abyssal CPU evaluators plus
    `REDUCED_MOTION` scale invariant and validator rejection checks.
  - `HosieryMaterialExtension` / `AbyssalVoidMaterialExtension` uniform packing
    parity and headless `BevyWeslHosieryPlugin` registration (12 permutations).

## Verification Gates

Run offline (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`) inside the project
Nix dev shell:

- `cargo fmt -p ef-bevy-renderer -p ef-gpu-offscreen -p bevy-wesl-hosiery -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-bevy-renderer -p ef-gpu-offscreen -p bevy-wesl-hosiery --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-bevy-renderer -p ef-gpu-offscreen -p bevy-wesl-hosiery --lib --tests`
- `python3 scripts/check_wall.py`
- Clean-room scan across all modified and added files (pure ASCII, zero AI
  attribution, zero host paths or ticket tags in `crates/`, zero forbidden test
  prefixes).
