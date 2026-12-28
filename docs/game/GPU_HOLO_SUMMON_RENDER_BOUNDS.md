# GPU Holo Summon Render Pass Budget and Layer Bounds

This document summarizes the deterministic bounds enforced by
`ef_gpu_holo_summon_render::holo_pass_budget_and_layer_bounds`.

## Invariants

1. **Zero Unsafe & Pure Integer Arithmetic**
   - Crate and module enforce `#![forbid(unsafe_code)]`.
   - Pure integer arithmetic only (zero floats, zero `HashMap`/`HashSet`,
     zero `std::time`, zero randomness).
   - Reuses `MAX_HOLO_DIMENSION` and `SCENE11_DEFAULT_SIZE`.

2. **Holographic Render Pass Budget Clamping**
   - `clamp_holo_frame_budget_us_pure` clamps frame budgets into
     `[100, 33_333]` us (default `4_000` us).
   - `allocate_holo_pass_budget_pure` guarantees
     `allocated_after_us <= frame_budget_us` and
     `granted_us + deferred_us == pass_cost_us`.

3. **Foil/Bloom Layer Stack Cap Bounds**
   - `clamp_foil_bloom_layers_pure` clamps stack caps into `[1, 16]`
     (default `4`).
   - `push_foil_bloom_layers_pure` guarantees `active_after <= cap` and
     `granted + rejected == add_layers`.

4. **Opacity Basis-Point Clamping**
   - `clamp_opacity_bps_pure` bounds opacity values to `0..=10_000` bps.
   - `blend_opacity_bps_pure` implements integer Porter-Duff source-over
     composition bounded inside `0..=10_000` bps.

5. **Formal Verification Hooks**
   - Includes two unconditional zero-escape `#[cfg(kani)]` harnesses:
     - `kani_holo_pass_budget_and_layer_cap_bounds`
     - `kani_opacity_bps_clamp_and_source_over_bounded`
