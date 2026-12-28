# G140 HoYoverse Model Catalog Audit (`ef-hoyo-model-catalog`)

Scope: Audit and harden `crates/ef-hoyo-model-catalog/src/` covering PMX binary
parsing bounds, path-traversal-safe catalog resolution, Bevy `SkinnedMesh` /
`avian3d` rig blueprint normalization, licensing gates, and clean-room hygiene.

## Findings & Fixes

1. **`Bdef4`/`Qdef` weight-sum overflow and `Inf` collider dimensions (`src/bevy_bridge.rs`)**
   - In `normalize_weights`, `[f32::MAX, f32::MAX, 0.0, 0.0]` passed `sanitize_weight`
     (`is_finite() && > 0.0`) but overflowed the `f32` sum to `f32::INFINITY`, collapsing
     all normalized vertex weights to `[0.0, 0.0, 0.0, 0.0]`.
   - Fix: Widen weight sum and division to `f64` and guard `!sum.is_finite()`.
   - In `build_rig_blueprint_with_options`, `rb.size[i].max(0.0)` allowed `f32::INFINITY`
     through to `ColliderShapeBlueprint` dimensions. Added `sanitize_nonneg` mapping
     non-finite or non-positive values to `0.0`.

2. **Path-traversal hardening in `safe_join` (`src/catalog.rs`)**
   - Rejected embedded NUL bytes (`'\0'`), Windows drive-letter prefixes (`C:...`) on all
     platforms, and dot-only paths resolving back to `root`.

## Verified Clean

- `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!` in `src/`.
- All non-ASCII bytes in `classifier.rs` (828 bytes) are strictly functional CJK
  Japanese/Chinese PMX keyword tables; zero non-ASCII comments exist across `src/*.rs`.
- `pmx.rs` enforces checked arithmetic, `PmxLimits`, finite version checks, and strict
  table-index bounds.
- Both `pmx_commercial_and_rig_flags.rs` and `skindentation_and_garter_rig_audit.rs`
  preserve intact zero-escape Kani harnesses and strict `Commercial` gating.
- No duplicate hash helpers added (existing `catalog::sha256_file` unchanged).

## Verification

- Added `crates/ef-hoyo-model-catalog/tests/g140_hoyo_model_catalog_audit_tests.rs` (2 tests).
- Verified offline locked gates: `cargo fmt --check`, `cargo clippy --lib --tests -D warnings`,
  focused `cargo test`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet`,
  and clean-room diff scan.
