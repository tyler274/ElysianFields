# G140 Bevy Renderer QA

Integration QA suite `crates/ef-bevy-renderer/tests/g140_bevy_renderer_qa_tests.rs`
validates three pure CPU/config contracts through the public API of `ef-bevy-renderer`
(`#![forbid(unsafe_code)]`, pure ASCII, zero live GPU adapter initialization):

1. **Render-graph compilation, VRAM sums, and DAG validation**:
   Verifies the 6-node `EfRenderGraph` across `DesktopHardwareRt`, `MobileHybridRt`, and
   `BrowserWebGpuPbr`, checks `EfNrcCacheNode` gating, VRAM summation, WebGPU compatibility,
   repeat `graph_digest` determinism, and fail-closed `DuplicateNode`, `MissingDependency`,
   and `CycleDetected` errors.
2. **Upscaler backend selection and fallback invariants**:
   Checks every `(PlatformRenderTarget, HardwareExecutionLabel)` pair so browser WebGPU,
   headless CI, and software WebGPU always fall back to `SvgfTaaFallback` (scale `0.67` on
   `MobileHybridRt`, `1.0` otherwise) with ray reconstruction and frame generation disabled,
   and verifies finite reconstruction output.
3. **Profiler budget enforcement and headless showcase determinism**:
   Verifies percentile ordering, fail-closed `MissingHardwareLabel`,
   `InsufficientProfilerSamples`, `InvalidTimingSample`, and `PassBudgetExceeded` errors,
   plus repeat digest equality, zero capacity growth, arena audit pass, and JSON round-trip
   of `run_bevy_renderer_showcase()`.
