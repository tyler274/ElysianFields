# G143.16 Pipeline, Model Catalog, and Release Packager QA

## Scope
Wave `G143.16` audits SHA-256 / FNV-1a delegation, commercial-vs-noncommercial
gating, tamper rejection, manifest determinism, and path hygiene across
`ef-card-art-audio-pipeline`, `ef-hoyo-model-catalog`, and
`ef-release-packager` with zero `Cargo.toml` / `Cargo.lock` edits.

## Digest Delegation Audit
- `crates/ef-hoyo-model-catalog/src/catalog.rs`:
  - `sha256_bytes` re-exports `ef_core::digest::sha256_hex`.
  - `sha256_file` streams 64 KiB chunks into `ef_core::digest::Sha256::new()`
    with zero duplicated FIPS 180-4 loop.
  - `pmx_commercial_and_rig_flags.rs` and `skindentation_and_garter_rig_audit.rs`
    use `ef_core::digest::fnv1a_64`.
- `crates/ef-card-art-audio-pipeline/src/mirror.rs` and
  `mirror_commercial_gate.rs`:
  - `sha256_hex` re-exports `ef_core::digest::sha256_hex`.
  - Gate digests use `ef_core::digest::fnv1a_64`.
- `crates/ef-release-packager/src/sha256.rs` and `packager.rs`:
  - `Sha256`, `sha256_bytes`, `sha256_hex`, and `fnv1a64` re-export
    `ef_core::digest` directly.

## Bugs Fixed
- `crates/ef-card-art-audio-pipeline/src/mirror.rs::validate_relative_path`
  (and `LocalMirrorManifest::new` trimming trailing slashes before validation):
  hardened to reject percent-encoded traversal/NUL sequences (`%2e`, `%2f`,
  `%5c`, `%00`), current-directory (`.`) and empty segments, and Windows
  drive-letter / URI scheme prefixes on segment 0.
- `crates/ef-release-packager/src/manifest.rs::validate_relative_bundle_path`:
  extended percent-encoded traversal check to also reject `%00`.

## Added Tests
- `crates/ef-card-art-audio-pipeline/tests/g143_pipeline_mirror_qa.rs`
- `crates/ef-hoyo-model-catalog/tests/g143_catalog_digest_license_qa.rs`
- `crates/ef-release-packager/tests/g143_packager_manifest_qa.rs`

## Verification
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-card-art-audio-pipeline -p ef-hoyo-model-catalog -p ef-release-packager -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-card-art-audio-pipeline -p ef-hoyo-model-catalog -p ef-release-packager --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-card-art-audio-pipeline -p ef-hoyo-model-catalog -p ef-release-packager --lib --tests`: PASS (139/139)
    - `ef-card-art-audio-pipeline`: 38/38 (lib 0, `bevy_plugin_tests` 0, `g140_card_art_audio_pipeline_audit_tests` 4, `g140_card_art_audio_pipeline_qa_tests` 3, `g141_art_audio_pipeline_qa` 3, `g143_pipeline_mirror_qa` 2, `mirror_commercial_gate_tests` 2, `pipeline_tests` 24)
    - `ef-hoyo-model-catalog`: 30/30 (lib 0, `g140_hoyo_model_catalog_audit_tests` 2, `g140_hoyo_model_catalog_qa_tests` 3, `g141_hoyo_catalog_qa` 3, `g142_pmx_bounds_qa` 3, `g143_catalog_digest_license_qa` 2, `g99_wuwa_catalog_tests` 4, `pmx_catalog_tests` 8, `pmx_commercial_and_rig_flags_tests` 2, `skindentation_and_garter_rig_audit_tests` 3)
    - `ef-release-packager`: 71/71 (lib 0, `cloud_distribution_manifest_tests` 4, `g140_release_packager_audit_tests` 3, `g140_release_packager_qa_tests` 3, `g141_release_packager_qa` 5, `g142_digest_delegation_qa` 1, `g143_iac_dist_manifest_qa` 4, `g143_packager_manifest_qa` 2, `g74_release_packager_tests` 29, `release_packager_tests` 20)
  - `python3 scripts/check_wall.py`: PASS (3736 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 6 added/edited files)
