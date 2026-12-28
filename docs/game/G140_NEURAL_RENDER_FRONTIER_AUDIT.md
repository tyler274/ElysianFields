# G140 Audit: `ef-neural-render-frontier`

Scope: `crates/ef-neural-render-frontier/src/` (`TTB-DVSM`, *DiffusionRenderer*, `LSS`, `8DNA` coop-vec BRDF, DLSS 5 semantic adapter bounds, non-finite float guards, division-by-zero checks, buffer caps, pure-ASCII diagnostics).

## Findings and Fixes

- `crates/ef-neural-render-frontier/src/coop_vec_mlp.rs`:
  - `CoopVecBrdfMlp::validate`: replaced raw `self.hidden_dim * self.input_dim` and `3 * self.hidden_dim` with `checked_mul`, failing closed with `FrontierError::InvalidConfig` instead of overflowing on untrusted/deserialized dimensions.
- `crates/ef-neural-render-frontier/src/diffusion_renderer.rs`:
  - `ForwardRelightPass::validate`: added `!len_sq.is_finite()` check so overflowing `key_light_dir` vectors (e.g. `[f32::MAX, 0.0, 0.0]`) fail closed with `FrontierError::InvalidManifest`.
- `crates/ef-neural-render-frontier/src/lss.rs`:
  1. Added `MAX_LSS_HOSIERY_CORDS` (`65_536`) and enforced it in `build_lss_hosiery_cords` via `FrontierError::BudgetExceeded` to prevent unbounded `Vec::with_capacity` allocation aborts.
  2. `LssSegment::aabb`: verified all 6 computed min/max bounds are finite, returning `FrontierError::NonFiniteOutput` on overflow.
  3. `build_lss_from_cloth_hair_budget`: replaced `.sum()` in capacity preallocation with `.fold(0_usize, usize::saturating_add)`.
- Verification notes:
  - All 7 `src/*.rs` files are pure ASCII with `#![forbid(unsafe_code)]`, and both zero-escape `#[cfg(kani)]` harnesses in `dlss5_semantic_adapter.rs` remain untouched.
- Regression tests added in `crates/ef-neural-render-frontier/tests/g140_neural_render_frontier_audit_tests.rs` (4 tests).
