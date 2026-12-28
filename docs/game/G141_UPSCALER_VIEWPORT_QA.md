# Wave G141 Upscaler and Viewport Plan QA (`DAB-2967`)

Scoped verification of `ef-upscaler-framegen-bridge` and
`ef-render-viewport-plan` on branch `feat/g141-upscaler-viewport-qa` (base
`027c4e90`). No `Cargo.toml`, `Cargo.lock`, or production crate source files
were modified.

## New Test Suites

1. `crates/ef-upscaler-framegen-bridge/tests/g141_upscaler_framegen_qa.rs`
   (`#![forbid(unsafe_code)]`, 5 tests):
   - `g141_zero_vram_budget_fails_closed_across_all_profiles`: confirms
     `vram_budget_mb = 0` rejects negotiation with
     `UpscalerError::VramBudgetExceeded` across Desktop RTX, Mobile hybrid, and
     WebGPU WASM profiles.
   - `g141_framegen_exact_vram_stepdown_and_incompatible_upscalers`: asserts
     exact `3x -> 2x -> Disabled` step-down boundaries at
     `base + upscaler + fg_vram - 1`, `VramBudgetExceeded` below
     `base + upscaler` even for `Disabled`, `Native`/`WasmTemporal`
     incompatibility disabling, desktop VRAM (`660 MiB`) failing closed against
     WebGPU's `192 MiB` budget, and WebGPU disabling frame generation even when
     VRAM fits (`128 MiB`).
   - `g141_preset_resolution_monotonicity_and_halton_jitter_uniqueness`:
     checks monotonic render-resolution scaling across `QualityPreset` tiers at
     4K, `phase_count = 0` rejection, 16 distinct Halton 2D offsets at
     `1920x1080` and `3840x2160`, and `MAX_DIMENSION_PX` safety.
   - `g141_streamline_scalars_constants_and_resource_tags`: verifies
     `validate_dlss5_guide_scalars`, remaining matrix/motion-vector/plane/FOV/aspect
     checks in `validate_common_constants`, and unique buffer IDs plus preserved
     dimensions in `build_dlss5_resource_tags`.
   - `g141_showcase_json_is_pure_ascii_and_digest_matches`: confirms showcase
     JSON is pure ASCII, non-zero digest, and lossless round-trip.

2. `crates/ef-render-viewport-plan/tests/g141_viewport_plan_qa.rs`
   (`#![forbid(unsafe_code)]`, 4 tests):
   - `g141_plan_clamps_tiny_dimensions_and_preserves_pass_invariants`: checks
     `0x0`, `1x1`, `63x63`, and `64x64` clamp to `64x64` across all 3 platforms
     and hero counts `0..=4`, preserving DAG validity, unique IDs, finite
     timings, and exact VRAM/time sums.
   - `g141_resolution_scaling_monotonicity_and_aspect_ratios`: verifies
     monotonic `total_estimated_ms` and `total_vram_mb` from `640x360` through
     `7680x4320`, WebGPU 8K fail-closed budget violations, and valid DAGs for
     ultra-wide (`5120x1440`, `3440x1440`) and portrait (`1080x1920`) aspects.
   - `g141_hosiery_validation_exhaustive_domain_and_non_finite_guards`: checks
     every numeric bound and non-finite guard on `HosieryPassSpec`, plus
     sanitization in `evaluate_hosiery_optical_sample` and
     `HosieryWeaveKind::to_optical_params`.
   - `g141_dag_validator_empty_three_cycle_and_permutation_determinism`: checks
     empty graph, 3-node cycle detection, and permutation-independent
     lexicographic topological ordering on a diamond DAG.

## Observed Cross-Module Contract Deltas (Non-Blocking)

- Dimension bounds differ across entry points:
  - `ef_render_viewport_plan::frame_graph::plan_viewport_render_graph` clamps
    minimum width/height to `64 px` with no upper clamp (relying on budget
    violation flags for oversized viewports).
  - `ef_render_viewport_plan::resolution_scale_and_pass_budget_bounds::compute_scaled_viewport_pure`
    clamps even-aligned dimensions to `320..=7_680 px`.
  - `ef_upscaler_framegen_bridge::validate_resolution` rejects values outside
    `1..=16_384 px` per axis.
- `ef_upscaler_framegen_bridge::plan_frame_generation` checks VRAM budget
  (`base + upscaler <= vram_budget_mb`) before WebGPU/compatibility disabling,
  so an oversized desktop request returns `VramBudgetExceeded` on WebGPU rather
  than silently returning `Disabled`.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-upscaler-framegen-bridge -p ef-render-viewport-plan -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-upscaler-framegen-bridge -p ef-render-viewport-plan --all-targets -- -D warnings`: pass (0 warnings, 0.50s)
- `cargo test -j 2 --offline --locked -p ef-upscaler-framegen-bridge -p ef-render-viewport-plan --lib --tests`: pass (**66/66**)
  - `ef-render-viewport-plan`: **31/31** (18 unit + 0 bevy_plugin + 3 g140 audit + 4 g140 qa + 4 g141 qa + 2 bounds)
  - `ef-upscaler-framegen-bridge`: **35/35** (0 unit + 0 bevy_plugin + 3 g140 audit + 2 g140 bridge audit + 4 g140 bridge qa + 5 g141 qa + 3 streamline_dlss5 + 18 integration)
- Clean-room scan and `python3 scripts/check_wall.py`: recorded at commit time.
