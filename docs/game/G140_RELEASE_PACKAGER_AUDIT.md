# G140 Deep Audit: `ef-release-packager`

## Scope
Deep code, logic, security, arithmetic, determinism, and clean-room audit of all 8 source files under `crates/ef-release-packager/src/`.

## Findings and Fixes

1. **`src/sbom.rs`** (High - stack overflow DoS):
   - `SpdxParser::parse_primary` recursed unboundedly on nested parentheses `(`, allowing crafted SPDX expressions to overflow the call stack. Added `MAX_SPDX_DEPTH = 32` failing closed with an error.

2. **`src/cloud_distribution_manifest.rs`** (High - traversal bypass, schema check, & redundant hashing):
   - `validate_download_base_url` did not reject percent-encoded traversal sequences (`%2e`, `%2f`, `%5c`). Added case-insensitive rejection matching `manifest::validate_relative_bundle_path`.
   - `verify_cloud_distribution_manifest` now explicitly checks `manifest.schema_version == CLOUD_MANIFEST_SCHEMA_VERSION`.
   - Removed redundant `sha256_bytes(bytes)` computation in `verify_cloud_artifact_bytes` (avoided hashing large artifacts twice).

3. **`src/packager.rs`** (Medium - URI scheme check & doc cleanup):
   - `is_external_url` now rejects `data:` and `javascript:` URIs in Browser WASM delivery checklists.
   - Removed duplicated doc-comment line above `fnv1a64` re-export.

4. **`src/sha256.rs`** (Low - overflow hygiene):
   - Switched `(data.len() as u64) * 8` to `.wrapping_mul(8)` in `Sha256::update`.

## Proof & Clean-Room Verification
- Crate root enforces `#![forbid(unsafe_code)]`; all 8 `src/*.rs` files are strictly pure ASCII.
- Both unconditional zero-escape proof harnesses in `src/cloud_distribution_manifest.rs` remain intact.
- Added regression tests in `crates/ef-release-packager/tests/g140_release_packager_audit_tests.rs`.
