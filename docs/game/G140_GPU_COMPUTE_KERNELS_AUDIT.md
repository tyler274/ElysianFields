# G140 Audit: `ef-gpu-compute-kernels`

Scope: `crates/ef-gpu-compute-kernels/src/` (GPU compute kernel dispatch bounds, workgroup overflow checks, non-finite float guards, buffer caps, pure-ASCII diagnostics).

## Findings and Fixes

- `crates/ef-gpu-compute-kernels/src/cpu_ref.rs`:
  1. `wrap_coord`: returned finite `center` (or `0.0`) when `val`, `center`, `half_extent`, or the wrapped output is non-finite, preventing `NaN` propagation.
  2. `step_rain_splash_cpu`: clamped `cam_center_dt[0..3]`, `box_half_extents_ground[0..3]`, `wind_fall[0..4]`, `rain_params[2..4]`, and per-particle `vel_life[3]` with `clamp_finite` instead of open-ended `.max()`/`.min()` so `+/-Infinity` uniforms stay finite.
  3. `compact_token_swarm_cpu`: required `pos` components, `pos_radius[3]`, and `dist` to be finite before marking a token visible, preventing infinite-position / infinite-radius records from bypassing distance, cone, and box culling.
- Verification notes:
  - All 5 `src/*.rs` files are pure ASCII with `#![forbid(unsafe_code)]`, and both zero-escape `#[cfg(kani)]` harnesses in `compute_dispatch_and_buffer_bounds.rs` remain untouched.
- Regression tests added in `crates/ef-gpu-compute-kernels/tests/g140_gpu_compute_kernels_audit_tests.rs` (2 tests).
