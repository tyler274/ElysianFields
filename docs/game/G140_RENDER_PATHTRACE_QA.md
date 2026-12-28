# G140.173 QA: `ef-render-pathtrace`

Clean-room integration QA suite verifying render-tier ray-bounce clamping,
frame/VRAM budget audits, SVGF/upscaler and ReSTIR safety invariants, NRC LRU
eviction, and deterministic JSON serialization.

Note: `ef-render-pathtrace` does not expose a crate-level hash digest;
determinism is verified via identical `RngState` resampling outcomes and
byte-identical pure-ASCII `serde_json` serialization round-trips.

## Test File

- `crates/ef-render-pathtrace/tests/g140_render_pathtrace_qa_tests.rs`

## Coverage

1. `ray_budget_and_bounce_clamping_across_tiers_and_profiles`: verifies
   `max_bounces` clamping across all 5 `RenderTier`s for `0` and `u8::MAX` ray
   depths, hidden pass-sum overrun detection, non-finite/negative timing
   rejection, and strict `0 MiB` radiance-cache caps on `Handheld60Hz` and
   `MobileWebGpu30Hz`.
2. `denoiser_svgf_and_restir_config_invariants`: verifies all 4
   `UpscalerBackend` implementations handle NaN/Inf/negative guides with bounded
   `history_weight` and disocclusion gating, `compute_svgf_edge_weight` stays
   bounded with degenerate sigmas, ReSTIR/MIS sanitize invalid PDFs and
   Jacobians, `validate_dual_tlas_reservoir` rejects non-zero `reserved_flags`,
   and `blend_radiance_style_lock_bps_pure` stays bounded at `u64::MAX`.
3. `deterministic_resampling_nrc_lru_and_json_roundtrip`: verifies seeded
   reservoir resampling/merge determinism, `NeuralRadianceCacheSim` validation,
   zero-capacity handling, firefly clamping, query-vs-peek LRU ordering, VRAM
   accounting, and pure-ASCII `TierSelectionPlan` / `FrameBudgetReport` JSON
   round-trips.
