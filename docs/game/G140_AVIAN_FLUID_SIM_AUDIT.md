# G140 Avian Fluid Sim Audit

Scope: `crates/avian-fluid-sim/src/`

## Findings and Hardening Changes

1. **Boundary sampling OOM caps & non-finite guards (`dfsph.rs`)**:
   - `sample_boundary_particles` previously computed unbounded `nx`, `ny`, `nz` for `Box` and unbounded `rings` for `Capsule`, risking instant OOM abort on large extents or `f32::INFINITY`.
   - Sanitized `spacing`, `half_extents`, `radius`, and `half_height` against non-finite values and capped box subdivisions to `1..=32` and capsule rings to `2..=64`.

2. **Overflow-safe GPU dispatch plan accounting (`plugin.rs`)**:
   - Replaced unchecked `items as u32`, `idx as u32`, `+=` totals, and byte multiplications inside `update_gpu_dispatch_plan` with `u32::try_from`, `saturating_add`, and `saturating_mul`.

3. **Edge bounds check & `NaN` export sanitization (`wet_cloth.rs`)**:
   - Guarded capillary diffusion edge loop against out-of-bounds `edge.a`/`edge.b` indices (prevents panic on invalid mesh edges).
   - Sanitized non-finite wetness values in `export_buffer` and replaced `as u32` with `u32::try_from`.

4. **Self-healing shed-mass accumulator (`character_runoff.rs`)**:
   - Guarded `state.total_shed_mass_kg` against corrupted `NaN`/negative values so `is_finite_and_non_negative()` is restored on the next shed step.

## Verified Clean

- Zero non-ASCII bytes across all files in `crates/avian-fluid-sim/src/`.
- `#![forbid(unsafe_code)]`, intact zero-escape Kani harnesses in `fluid_particle_and_wetness_bounds.rs`.

## Regression Tests

- `crates/avian-fluid-sim/tests/g140_avian_fluid_sim_audit_tests.rs`:
  - `sample_boundary_particles_caps_extreme_shapes_and_sanitizes_non_finite`
  - `wet_cloth_ignores_out_of_bounds_edges_and_sanitizes_nan_export`
  - `character_runoff_self_heals_nan_total_shed_mass`
