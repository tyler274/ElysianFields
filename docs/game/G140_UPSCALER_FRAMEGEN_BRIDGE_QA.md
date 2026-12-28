# G140 Upscaler and Frame-Generation Bridge QA

Clean-room QA verification summary for `crates/ef-upscaler-framegen-bridge`.

## Scope

New integration suite:
- `crates/ef-upscaler-framegen-bridge/tests/g140_upscaler_framegen_bridge_qa_tests.rs`

Zero changes were made to crate source files, `Cargo.toml`, or `Cargo.lock`.

## Verified Invariants

1. **Backend Selection, Fallback, and VRAM Clamping** (`qa_backend_selection_fallback_and_vram_clamping`)
   - `validate_resolution` accepts `[1, MAX_DIMENSION_PX]` per axis and rejects `0` or `MAX_DIMENSION_PX + 1`.
   - `UpscalerBackend::working_vram_mb` enforces a positive floor at `1x1` and scales monotonically across `1x1 -> 1280x720 -> 1920x1080 -> 3840x2160`.
   - `negotiate_upscaler` executes the double fail-closed fallback (`WasmTemporal -> Native/Dlaa` when WebGPU lacks `COMPUTE_SHADERS`), enforces NVIDIA `TENSOR_CORES` and `RAY_RECONSTRUCTION` gates, enforces Apple `METAL_FX`, and honors the exact VRAM budget boundary (`==` succeeds, `- 1` falls back).
   - `build_capability_matrix` matches `check_backend_support` across `desktop_rtx`, `mobile_hybrid`, and `webgpu_wasm` profiles and rejects out-of-range resolutions.

2. **Scale Ratio, Jitter Phase, and Reactive Mask Bounds** (`qa_scale_ratio_jitter_phase_and_reactive_mask_bounds`)
   - Every `QualityPreset::ALL` clamps render resolution inside `[1, display]` at `1x1` and `MAX_DIMENSION_PX`, keeps `texture_mip_bias_ev() <= 0.0`, and emits phase counts inside `8..=128`.
   - `generate_halton_jitter_sequence` accepts boundary phase counts `1` and `MAX_JITTER_PHASE_COUNT`, rejects `MAX_JITTER_PHASE_COUNT + 1`, bounds `render_offset_px` to `[-0.5, 0.5]`, bounds `scaled_offset_px` by `0.5 * render_to_display_ratio`, and cycles modulo `phase_count`.
   - `build_reactive_mask_directive` rejects non-finite and non-positive coverage and enforces bounded weights, history clamping, and non-negative mip bias across all four `HosieryWeaveKind` variants with `VFX_ADDITIVE` and `Background` reservoir layers.

3. **Frame-Generation Latency, VRAM Bounds, and UI Bypass** (`qa_framegen_latency_vram_bounds_and_ui_bypass_contract`)
   - `Disabled` mode yields `0` MiB VRAM and `0.0` ms overhead; `Interpolated2x`/`Interpolated3x` enforce `1x1` VRAM floors (`90`/`145` MiB) and monotonic scaling.
   - `default_latency_cap_ms` orders `DesktopHardwareRt < MobileHybridRt < BrowserWebGpuPbr`.
   - `estimate_end_to_end_latency_ms` clamps queue depth to `1` when Reflex pacing is active and floors queue depth at `1` otherwise.
   - `plan_frame_generation` rejects non-finite/negative timings and invalid latency caps, steps down `3x -> 2x -> Disabled` under tight caps, disables when `MOTION_VECTORS` is missing, and reports `ReflexPacingMode::Standard` without `LOW_LATENCY_REFLEX`.
   - `validate_ui_bypass_strict` rejects either `!excluded_from_interpolation` or `!post_framegen_composite` while framegen is active and allows `Disabled` mode.

4. **Streamline Constants, ReSTIR Policy, and Showcase Digest Determinism** (`qa_streamline_constants_restir_and_showcase_digest_determinism`)
   - `run_upscaler_framegen_showcase` and `run_upscaler_framegen_showcase_json` are deterministic with non-zero `report_digest`, `all_budgets_ok == true`, matching `desktop_jitter_phases`, and lossless JSON round-trip.
   - `validate_common_constants` rejects zero viewports, non-finite jitter, non-positive near plane, `camera_fov == PI`, and negative aspect ratio.
   - `validate_dlss5_guide_config` accepts exact `MAX_STYLE_LOCK_BPS` and rejects out-of-bounds global and per-class weights.
   - `validate_restir_policy` rejects contradictory `OffWithDlssRr` and `DisabledWebGpu` configurations.
