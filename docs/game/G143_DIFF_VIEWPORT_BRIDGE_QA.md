# G143 Diff Render, Viewport Plan, and WGPU Bridge QA

## Scope
Audited and added targeted regression QA across:
- `crates/ef-diff-render`
- `crates/ef-render-viewport-plan`
- `crates/ef-viewport-wgpu-bridge`

Zero `Cargo.toml` or `Cargo.lock` edits. Zero production bugs required modification.

## Regression Suites Added
- `crates/ef-diff-render/tests/g143_diff_metrics_qa.rs` (3 tests):
  zero-dim/overflow frame and invalid-threshold rejections, `1x1` identical frame
  finite PSNR/SSIM caps, non-finite HDR candidate fail-closed reporting with
  finite metrics, `linear_to_srgb`/`srgb_to_oklab`/`oklab_delta_e` sanitization,
  heatmap PNG emission, and pure-integer pixel conservation bounds.
- `crates/ef-render-viewport-plan/tests/g143_viewport_plan_bounds_qa.rs` (3 tests):
  even-aligned clamped dynamic resolution scaling across extreme dimensions,
  overflow-safe pass-budget allocation with `FullQuality`/`ScaledResolution`/
  `ReducedEffects` downgrade tiers, and multi-platform DAG/VRAM/timing finiteness.
- `crates/ef-viewport-wgpu-bridge/tests/g143_wgpu_bridge_desc_qa.rs` (3 tests):
  WebGPU surface dimension and FPS pacing bounds, cross-platform descriptor
  compilation validation, and rejection of duplicate pass IDs, non-finite timing,
  incompatible depth-in-color formats, and `AccelerationStructure` bindings on
  `BrowserWebGpuPbr`.
