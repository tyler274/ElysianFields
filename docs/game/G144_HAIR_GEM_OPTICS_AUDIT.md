# G144 Hair and Gemstone Optics Audit (`DAB-3115`)

Scope: `[G144.24]` deep audit and targeted fixes across `bevy-any-hair`,
`bevy-wesl-hair`, `bevy-gemcut-core`, and `bevy-wesl-gemstone`. Zero
`Cargo.toml`, `Cargo.lock`, or rules files modified.

## Production Fixes

1. **`crates/bevy-wesl-gemstone/src/cpu_ref.rs`**
   - `xyz_to_linear_srgb` and `spectral_absorption_coeff`: sanitize non-finite
     inputs via `finite_nonneg` / `clamp_finite` so `NaN`/`+/-Inf` cannot leak.
   - `intersect_convex_polyhedron` and `intersect_capped_cylinder`: fail closed
     (`None`) on non-finite ray origin/direction, plane distances, mandrel
     origin, quadratic coefficients, or intersection distances.
   - `refraction_angular_spread_rad`, `procedural_relief_height`,
     `eval_intaglio_relief_normal`, and `trace_intaglio_parallax_uv`: replace
     raw `NaN`-propagating `.clamp(...)` calls with `clamp_finite` /
     `finite_nonneg`.
2. **`crates/bevy-gemcut-core/src/optics.rs`**
   - `MineralProfile::calibrated`: sanitize non-finite `ri_d` and
     `dispersion_fc`.
   - `intersect_convex_enter` and `intersect_convex_exit`: fail closed (`None`)
     on non-finite ray origin/direction, dot products, or hit parameter `t`.
3. **`crates/bevy-any-hair/src/scalp.rs`**
   - `ScalpEllipsoid::signed_distance`: return `0.0` on non-finite `point`,
     `center`, or `radii`.
   - `ScalpProxy::query_clearance`: return finite fallback on non-finite `point`
     and when BVH traversal finds no finite hit (`!best_dist_sq.is_finite()`),
     preventing `-f32::INFINITY` clearance leaks.
   - `closest_point_on_triangle`: reject non-finite inputs and guard degenerate
     or non-finite denominators across all Voronoi edge and barycentric cases.

`crates/bevy-wesl-hair` passed audit with zero production defects found.

## Regression Suites Added (`#![forbid(unsafe_code)]`)

- `crates/bevy-any-hair/tests/g144_any_hair_audit_qa.rs` (2 tests)
- `crates/bevy-wesl-hair/tests/g144_wesl_hair_audit_qa.rs` (2 tests)
- `crates/bevy-gemcut-core/tests/g144_gemcut_optics_audit_qa.rs` (2 tests)
- `crates/bevy-wesl-gemstone/tests/g144_wesl_gemstone_audit_qa.rs` (1 test)

## Verification Gates

Run offline (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`) inside the project
Nix dev shell:

- `cargo fmt -p bevy-any-hair -p bevy-wesl-hair -p bevy-gemcut-core -p bevy-wesl-gemstone -- --check`
- `cargo clippy -j 2 --offline --locked -p bevy-any-hair -p bevy-wesl-hair -p bevy-gemcut-core -p bevy-wesl-gemstone --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p bevy-any-hair -p bevy-wesl-hair -p bevy-gemcut-core -p bevy-wesl-gemstone --lib --tests`
- `python3 scripts/check_wall.py`
- Clean-room scan across all modified and added files.
