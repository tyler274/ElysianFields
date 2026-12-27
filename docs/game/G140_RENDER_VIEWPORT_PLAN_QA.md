# G140.174: Render Viewport Plan Resolution, DAG & Digest QA

Scope: headless pure-Rust QA coverage for `crates/ef-render-viewport-plan`
verifying resolution-scale and aspect-ratio clamping, even alignment, pass
budget allocation downgrade boundaries, render-graph DAG validation, anti-moire
filter bounds, and deterministic multi-platform showcase digests.

## Covered Invariants

1. **Resolution Scale, Alignment & Pass Budget Extremes** (`resolution_scale_alignment_and_budget_allocation_extremes`)
   - Verifies `clamp_resolution_scale_bps_pure` (`5_000..=10_000`),
     `align_even_clamped_px_pure` (`320..=7_680` even), and
     `compute_scaled_viewport_pure` on extreme aspect ratios (`100x7680`, `7680x100`)
     and `u32::MAX` dimensions, plus `ScaledViewportDimensions` JSON round-trip.
   - Verifies exact 75% downgrade boundary (`ScaledResolution` vs `ReducedEffects`)
     and overflow-safe `u64::MAX` pass requests in `allocate_pass_budgets_pure`.

2. **Render-Pass DAG Validation & Error Guards** (`render_pass_dag_validation_ordering_and_error_guards`)
   - Verifies `validate_pass_dag` accepts canonical plans across all three
     `PlatformRenderTarget::ALL` variants.
   - Verifies fail-closed rejection of `DuplicatePassId`, `MissingDependency`, and
     `CycleDetected` with pure-ASCII `Display` formatting.

3. **Anti-Moire Filter & Mip-Bias Bounds** (`anti_moire_filter_floor_and_mip_bias_bounds_hold`)
   - Verifies finite bounded floors (`0.0..=1.0`) and mip-bias EV values
     (`0.0..=MAX_ANTI_MOIRE_MIP_BIAS_EV`) across open-lattice and sheer weave kinds,
     including `NaN` coverage handling.

4. **Multi-Platform Showcase Digest & JSON Round-Trip** (`multi_platform_showcase_digest_and_json_roundtrip`)
   - Verifies `plan_all_platform_viewports_showcase()` determinism, non-zero
     `plans_digest`, pass count hierarchy (`desktop >= mobile >= webgpu`), FPS
     targets (`60`/`60`/`30`), and `MultiPlatformRenderReport` JSON round-trip.

## Verification Files

- `crates/ef-render-viewport-plan/tests/g140_render_viewport_plan_qa_tests.rs`
- `docs/game/G140_RENDER_VIEWPORT_PLAN_QA.md`
