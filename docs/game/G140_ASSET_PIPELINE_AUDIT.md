# G140 Asset Pipeline Audit

## Scope

Audited all 8 source files under `crates/ef-asset-pipeline/src/`:

- `lib.rs`, `error.rs`, `manifest.rs`, `art_material.rs`, `audio_graph.rs`, `mesh_rig.rs`, `storytold_bridge.rs`, `import_manifest_and_hash_bounds.rs`
- Checked path traversal safety, manifest/atlas/audio/rig validation completeness, overflow/saturation, `#![forbid(unsafe_code)]`, pure ASCII compliance, and Kani harness integrity.

## Findings and Fixes

1. **Crate-root `#![forbid(unsafe_code)]`** (`lib.rs`):
   - Promoted `#![forbid(unsafe_code)]` to the crate root (previously declared only inside `import_manifest_and_hash_bounds.rs`).
2. **Non-ASCII glyph in diagnostic message** (`mesh_rig.rs`):
   - Replaced `U+00B1` (`+/-`) in the `SkinWeightSumMismatch` diagnostic message so all `src/*.rs` files are 100% pure ASCII.
3. **PBR channel `asset_key` traversal validation** (`art_material.rs`):
   - Reused `validate_logical_asset_key` on non-empty `PbrChannelSpec::asset_key` entries inside `validate_material_manifest`, rejecting `..` traversal, absolute paths, control bytes, and shell metacharacters.
4. **Trimmed boss-phase edge comparisons** (`audio_graph.rs`):
   - Trimmed `from_stem_id`, `to_stem_id`, and `stinger_stem_id` in `validate_edges` to match `stem_map`'s trimmed keys, closing a self-loop / duplicate-edge bypass on whitespace-padded stem IDs.
5. **Saturating manifest issue aggregation** (`manifest.rs`):
   - Switched `mesh_issues`, `material_issues`, and `total_issues` accumulation to `saturating_add`.
6. **Verified clean**:
   - Zero `.unwrap()`/`.expect()`/`panic!`/`unsafe` in `src/`, and both zero-escape `#[cfg(kani)]` harnesses in `import_manifest_and_hash_bounds.rs` remain intact.

## Verification

Added `crates/ef-asset-pipeline/tests/g140_asset_pipeline_audit_tests.rs` (3 tests) and ran offline inside `nix develop` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `cargo fmt -p ef-asset-pipeline -- --check`
- `cargo clippy -j 2 -p ef-asset-pipeline --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-asset-pipeline --lib --test g140_asset_pipeline_audit_tests --test g140_asset_pipeline_qa_tests --test import_manifest_and_hash_bounds_tests --test asset_pipeline --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff and pure-ASCII scan
