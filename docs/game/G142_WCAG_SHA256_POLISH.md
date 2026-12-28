# G142.9 WCAG Linear Luminance and SHA-256 Delegation Polish

Zero `Cargo.toml` / `Cargo.lock` edits. All changes are strictly additive or
behavior-preserving re-exports onto `ef-core`.

## Changes

1. `crates/ef-ui-catalog/src/theme.rs` & `src/lib.rs`:
   - Added `wcag_relative_luminance_x10000(color: SrgbColor) -> u32` and
     `wcag_contrast_ratio_x100(foreground: SrgbColor, background: SrgbColor) -> u32`
     delegating directly to `relative_luminance` and `contrast_ratio`.
   - Left Kani-verified `integer_luminance_x10000_pure` untouched for API
     compatibility.
   - Added `crates/ef-ui-catalog/tests/g142_wcag_linear_qa.rs` (1 test) proving
     mid-gray `SrgbColor::rgb(128, 128, 128)` yields `2_159` under linearized
     WCAG 2.1 vs `5_019` under the raw BT.709 integer approximation, plus
     endpoint and symmetry checks.
2. `crates/ef-release-packager/src/sha256.rs`:
   - Removed the redundant local FIPS 180-4 `H0`/`K` constants, `struct Sha256`,
     and `compress()` loop (216 lines removed) and re-exported
     `pub use ef_core::digest::{Sha256, sha256 as sha256_bytes, sha256_hex};`
     directly (preserving `new()`, `update()`, `finalize()`, and `Default`).
   - Added `crates/ef-release-packager/tests/g142_digest_delegation_qa.rs`
     (1 test) verifying NIST vectors and streaming/chunked byte-for-byte parity
     with `ef_core::digest`.
3. `crates/ef-mtg-importer`:
   - Audited `src/`: zero local SHA-256 compression loops exist;
     `src/lfs_pack.rs` already re-exports `pub use ef_core::digest::sha256_hex;`.
     No code edits required.

## Verification Gates

- `cargo fmt -p ef-ui-catalog -p ef-mtg-importer -p ef-release-packager -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-ui-catalog -p ef-mtg-importer -p ef-release-packager --all-targets -- -D warnings`: PASS (0 warnings, 7.88s)
- `cargo test -j 2 --offline --locked -p ef-ui-catalog -p ef-mtg-importer -p ef-release-packager --lib --tests`: PASS (`103/103`)
  - `ef-ui-catalog`: `19/19` (lib `9`,
    `catalog_entry_and_contrast_bounds_tests` `2`,
    `g140_ui_catalog_audit_tests` `4`, `g142_sec6_ui_catalog_qa` `3`,
    `g142_wcag_linear_qa` `1`)
  - `ef-mtg-importer`: `19/19` (lib `0`, `g140_mtg_importer_audit_tests` `3`,
    `g140_mtg_importer_qa_tests` `3`, `g141_mtg_importer_qa` `2`,
    `importer_pipeline` `7`,
    `universal_import_bounds_and_sanitization_tests` `4`)
  - `ef-release-packager`: `65/65` (lib `0`,
    `cloud_distribution_manifest_tests` `4`,
    `g140_release_packager_audit_tests` `3`,
    `g140_release_packager_qa_tests` `3`, `g141_release_packager_qa` `5`,
    `g142_digest_delegation_qa` `1`, `g74_release_packager_tests` `29`,
    `release_packager_tests` `20`)
- `python3 scripts/check_wall.py`: PASS (`3640 file(s) scanned, 0 violations`)
