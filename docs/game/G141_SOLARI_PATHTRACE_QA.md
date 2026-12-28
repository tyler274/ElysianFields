# G141.68 QA Report: Solari Lighting & Path Tracing

## Scope

- Crates inspected and tested:
  - `crates/ef-solari-lighting` (`tests/g141_solari_lighting_qa.rs`)
  - `crates/ef-render-pathtrace` (`tests/g141_render_pathtrace_qa.rs`)
- Zero `Cargo.toml`, `Cargo.lock`, or runtime source edits.

## Verified Invariants

### `ef-solari-lighting`

- **Policy & reservoir stride guards**: `UPSTREAM_UNIFIED_RESERVOIR_BYTES` and `SOLARI_DLSS5_RESERVOIR_BYTES` equal `48`; `validate_policy` enforces `allow_spatial_radius_halving == false` and rejects halving with `SolariError::SpatialRadiusHalvingBanned`.
- **DLSS 5 policy & fallback**: `validate_solari_dlss5_policy` enforces reservoir stride, `[-16_000, 16_000]` mEV exposure, `[0, 10_000]` bps style-lock, and `0..=7` semantic class IDs; `resolve_solari_dlss5_mode` and `select_solari_fallback_mode_pure` always select `NativePbrFallback` on mobile/WebGPU or when hardware RT/neural compute is unavailable.
- **PSR guide-buffer validation**: all rules in `canonical_psr_catalog()` pass `validate_guide_buffer` with finite positive `vrpt_priority_weight`; missing depth or `NaN` roughness fails closed.
- **Determinism**: `run_solari_lighting_showcase()` reproduces identically with identical `report_digest`, and every preset in `all_destination_solari_presets()` produces a stable non-zero digest.

### `ef-render-pathtrace`

- **Compact dual-TLAS reservoir ABI & guards**: `CompactDualTlasReservoir` is exactly `48` bytes; `validate_dual_tlas_reservoir` rejects `spatial_radius_halved != 0`, out-of-range `mis_weight_bps`, positive `weight_sum_micro` with zero `target_pdf_micro`, unknown semantic class IDs (`>= 8`), and non-zero reserved flags; `blend_radiance_style_lock_bps_pure` stays bounded inside `[min, max]` even near `u64::MAX`; `resolve_neural_pt_backend` falls back natively when an external SDK is absent.
- **ReSTIR non-finite sanitization & determinism**: `update_reservoir` handles `NaN` radiance and infinite/zero-source PDFs without corrupting estimates, and identical `RngState` seeds produce identical reservoir state.
- **BVH & ray safety**: empty `BvhTree` returns `None`; degenerate zero-area triangles are skipped cleanly while valid hits return finite positions/normals; `NaN`, zero-length, and inverted-interval rays return `None`.

## Gaps Observed

- No blocking bugs were encountered during QA execution.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-solari-lighting -p ef-render-pathtrace -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-solari-lighting -p ef-render-pathtrace --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-solari-lighting -p ef-render-pathtrace --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 3 added files.
