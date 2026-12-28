# G140 Deep Audit: `ef-viewport-wgpu-bridge`

## Scope

Deep security, bounds, overflow/underflow, determinism, pure-ASCII, and
clean-room audit of `crates/ef-viewport-wgpu-bridge` (`#![forbid(unsafe_code)]`,
headless-validated GPU render-pass descriptors and 16-byte-aligned hosiery
uniform parameter blocks).

Audited files:
- `crates/ef-viewport-wgpu-bridge/src/lib.rs`
- `crates/ef-viewport-wgpu-bridge/src/descriptors.rs`
- `crates/ef-viewport-wgpu-bridge/src/hosiery_uniforms.rs`
- `crates/ef-viewport-wgpu-bridge/src/surface_and_frame_pacing_bounds.rs` (untouched; 2 Kani harnesses preserved)
- `crates/ef-viewport-wgpu-bridge/src/bevy_plugin.rs` (optional `bevy-plugin` feature)

## Findings and Fixes

1. **WebGPU `MAX_SURFACE_DIM` upper-bound enforcement (`src/descriptors.rs`)**:
   - Previously, `compile_pass_descriptors` only rejected zero viewport
     dimensions and `validate_pass_descriptors` only rejected zero attachment
     dimensions, even though `surface_and_frame_pacing_bounds::MAX_SURFACE_DIM`
     (`8_192`) defines the WebGPU guaranteed maximum 2D texture dimension.
   - Enforced `<= MAX_SURFACE_DIM` on `plan.width`/`plan.height` in
     `compile_pass_descriptors` (returning `BridgeError::InvalidDimensions`) and
     on every color and depth attachment in `validate_pass_descriptors`
     (returning `BridgeError::InvalidAttachmentDimensions`).

2. **Finite total timing and saturating bind counts (`src/descriptors.rs`)**:
   - Individual pass `estimated_ms` values were checked for finiteness, but
     summing large finite values could overflow `total_estimated_ms` to
     `f32::INFINITY`. Added an explicit `!total_estimated_ms.is_finite()` check
     failing closed with `BridgeError::InvalidPassTiming`.
   - Switched `total_bind_entries` summation to `saturating_add`.

3. **Length-prefixed graph digest framing (`src/descriptors.rs`)**:
   - Updated `compute_graph_digest` to length-prefix variable-length strings and
     collections and emit presence tags for optional `dispatch_groups` and
     `depth_attachment` fields, preventing boundary-shift hash collisions.

4. **Pure-ASCII docs and full uniform finiteness check (`src/hosiery_uniforms.rs`)**:
   - Replaced non-ASCII glyphs in doc comments (`U+00D7` multiplication sign and
     `U+00E9` accented `e`) with pure ASCII (`x`, `moire`).
   - Extended `build_hosiery_uniform_block` finiteness checks to cover all float
     fields (`denier`, `anisotropic_ratio`, `mip_bias_ev`,
     `moire_filter_strength`, `fresnel_f0`, and `transmission_rgb`).

## Regression Tests Added

Added `crates/ef-viewport-wgpu-bridge/tests/g140_viewport_wgpu_bridge_audit_tests.rs`
(4 tests, `#![forbid(unsafe_code)]`, pure ASCII):
- `compile_rejects_dimensions_above_max_surface_dim`
- `validator_rejects_attachments_above_max_surface_dim`
- `compile_rejects_total_estimated_ms_overflow_to_infinity`
- `graph_digest_distinguishes_prefix_boundary_shifts`

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-viewport-wgpu-bridge -- --check`: PASS
- `cargo clippy -j 2 -p ef-viewport-wgpu-bridge --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-viewport-wgpu-bridge --lib --tests --offline --locked`: PASS (25/25 total: 16 lib, 0 feature-gated `bevy_plugin_tests`, 4 `g140_viewport_wgpu_bridge_audit_tests`, 3 `g140_viewport_wgpu_bridge_qa_tests`, 2 `surface_and_frame_pacing_bounds_tests`)
- `python3 scripts/check_wall.py`: PASS (3479 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Direct External Deps: 0`, `Merge Candidates: 0`)
- Pure-ASCII and clean-room scan across `crates/ef-viewport-wgpu-bridge/**/*.rs`: PASS
