# DLSS 5 3D-Guided Neural Path Tracing WGSL Compute Shaders

Clean-room, portable WGSL compute shaders (zero hardware extensions) and
16-byte-aligned uniform validation contracts in `crates/ef-shader-lab`.

## Shaders

1. **`assets/shaders/dlss5_3d_guided_neural_radiance.wgsl`**
   - Entry point: `cs_dlss5_neural_radiance` (`@workgroup_size(8, 8, 1)`).
   - Consumes G-buffer (normal, depth, roughness, semantic class ID `0..=7`,
     diffuse/specular albedo, primary Solari radiance) and `TTB-DVSM`
     fast-weight tile coefficients.
   - Semantic classes: `default`, `skin`, `hosiery`, `velvet`, `satin`,
     `clear_vinyl`, `gemstone`, `foil`.
   - Enforces zero-NaN energy-conservation clamps and artist style-lock blend
     (`0..=10_000` BPS).

2. **`assets/shaders/dlss5_neural_ray_reconstruction.wgsl`**
   - Entry point: `cs_dlss5_neural_ray_recon` (`@workgroup_size(8, 8, 1)`).
   - Full-resolution spatiotemporal ray reconstruction using motion vectors,
     disocclusion/reactive mask, and hosiery/gemstone transparency mask.
   - Explicitly forbids spatial radius halving (`forbid_spatial_radius_halving == 1`)
     to preserve specular, subsurface, hosiery weave, and gemstone refraction
     micro-detail with finite clamped outputs.

## Host Contracts & Formal Harnesses

- `crates/ef-shader-lab/src/dlss5_neural_pt.rs` validates both 64-byte
  16-byte-aligned uniform blocks (`Dlss5NeuralRadianceUniforms`,
  `Dlss5RayReconUniforms`) and compiles both shaders via `naga 30.0.2` to
  WGSL, SPIR-V, and MSL.
- `#[cfg(kani)]` harnesses (zero assumption escapes):
  - `proof_dlss5_uniform_sizes_and_alignment_exact`
  - `proof_style_lock_bps_and_energy_clamp_bounds`

## Offline Verification

Run with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-shader-lab -- --check`
- `cargo clippy -p ef-shader-lab --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-shader-lab --offline --locked`
- `cargo test -p ef-shader-lab --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
