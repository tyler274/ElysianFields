# G140.64 Viewport wgpu Bridge DPR, Resize, and Format Fallback QA

Pure-CPU integration QA suite in `crates/ef-viewport-wgpu-bridge/tests/g140_viewport_wgpu_bridge_qa_tests.rs` verifying surface resolution clamping, saturating DPR resize safety, frame-pacing budgets, texture format partitioning, and cross-platform WebGPU descriptor validation with zero GPU device initialization (`#![forbid(unsafe_code)]`).

Note: `ef-viewport-wgpu-bridge` handles surface dimension clamping, pixel counting, frame pacing, and pass descriptor format validation; DPR scaling math itself is supplied by callers and tested here through saturating multiplication into `clamp_surface_size_pure` and `checked_surface_pixel_count_pure`.

## Covered Flows

1. **Resolution clamping and saturating DPR resize** (`surface_resolution_dpr_resize_and_saturation_stay_bounded`): scales canonical logical viewports by `1x`, `2x`, `3x`, and `u32::MAX`, verifies clamped bounds and exact `u64` pixel counts, and confirms fail-closed zero/oversize rejection in `validate_surface_size_pure`.
2. **Frame pacing and format descriptor invariants** (`frame_pacing_budgets_and_format_descriptors_are_monotonic_and_strict`): asserts strictly decreasing microsecond budgets across `30/60/120/240` FPS and clean color/depth partitioning across all 5 `TextureFormatDesc` variants.
3. **Cross-platform pass graph and incompatible format rejection** (`cross_platform_pass_graph_webgpu_compatibility_and_format_mismatch_rejection`): checks digest determinism and WebGPU compatibility across Desktop, Mobile, and WebGPU graphs from `build_wgpu_pass_descriptors_showcase()`, and verifies `validate_pass_descriptors` fails closed with `IncompatibleAttachmentFormat` when a color slot receives `Depth32Float`.
