# Wave G141 Release Gate and Packager QA (`DAB-2973`)

Scoped verification of `ef-release-packager` and `ef-live-release-gate` on
branch `feat/g141-release-gate-qa` (base `cc290a69`). No `Cargo.toml`,
`Cargo.lock`, or production crate source files were modified.

## New Test Suites

1. `crates/ef-release-packager/tests/g141_release_packager_qa.rs`
   (`#![forbid(unsafe_code)]`, 5 tests):
   - `g141_bundle_manifest_tamper_unsorted_and_payload_replay`: verifies
     deterministic path sorting, `MissingArtifact`, `SizeMismatch`, same-length
     1-byte flip `ChecksumMismatch`, `UnsortedEntries`, `TotalSizeMismatch`, and
     `DuplicatePath` rejections.
   - `g141_path_traversal_and_mount_edge_cases`: tests trailing slash, double
     slash, `.`/`..` segments, `MAX_ARCHIVE_PATH_LEN + 1`, CR/LF/DEL control
     bytes, uppercase `%2F`/`%5C`, desktop mount rejection, and missing Wasm
     mount rejection.
   - `g141_packager_commercial_gate_and_wasm_checklist_enforcement`: confirms
     `Commercial` fails closed across all 3 non-commercial license classes while
     `NonCommercial` succeeds with an `attribution_ledger`, and verifies empty
     license ID, non-offline artifact, size-budget overrun, and missing Wasm
     config rejections.
   - `g141_integrity_table_spdx_expression_and_sbom_guards`: verifies integrity
     table key/path mismatch detection, SPDX `WITH`/unclosed-paren/trailing/empty
     rejections plus `OR`/`AND` allowlist logic, SBOM empty/unpinned/missing-license/duplicate
     rejections, and pure-ASCII sorted CycloneDX 1.5 JSON output.
   - `g141_incremental_sha256_matches_ef_core_and_checksums_file_sorts`: checks
     incremental `Sha256` parity with `ef_core::digest::sha256_hex` across
     `0`, `3`, `55`, `56`, `64`, and `140_000` bytes, plus sorted
     `SHA256SUMS` formatting and invalid hex rejection.

2. `crates/ef-live-release-gate/tests/g141_live_release_gate_qa.rs`
   (`#![forbid(unsafe_code)]`, 5 tests):
   - `g141_all_domain_regressions_aggregate_without_short_circuit`: breaks
     version, monotonic counts, formal proofs, corpus, packaging, and voice
     licensing simultaneously and confirms every domain emits sorted blockers
     with no short-circuit and a valid scorecard signature.
   - `g141_commercial_vs_noncommercial_voice_gate_matrix`: checks `Commercial`
     blocking shipped cloned voices and `non_commercial_only` presets,
     `NonCommercial` attribution counting, and `NarratorLockBroken` on missing
     or non-commercial narrator records.
   - `g141_packaging_gate_payload_replay_and_sbom_failure_modes`: replays full
     4-platform raw payloads, verifies 1-byte macOS payload flip ->
     `ManifestInvalid`, `expected_sbom_sha256` mismatch -> `SbomDigestMismatch`,
     high `min_sbom_components` -> `SbomIncomplete`, duplicate platform ->
     `PlatformMissing`, and desktop Wasm mount -> `WasmMountInvalid`.
   - `g141_quorum_accounting_overflow_and_verdict_downgrade_matrix`: confirms
     unconserved mandatory count rejects, passing quorum never upgrades `Hold`
     or `Reject`, and `u32::MAX` overflow fails closed on `Fail`, `Skip`, and
     `required_total`.
   - `g141_showcase_json_is_pure_ascii_and_scorecard_tamper_fails_digest`:
     verifies pure-ASCII showcase JSON free of absolute home/tmp paths and
     confirms mutating `release_version` or domain summaries fails
     `verify_digest()`.

## Observed Non-Blocking DRY / Contract Gaps

- `crates/ef-release-packager/src/sha256.rs` retains a local incremental
  `Sha256` struct (`H0`, `K`, `compress`) alongside re-exporting
  `ef_core::digest::{sha256, sha256_hex}` (verified matching across padding
  boundaries above).
- `crates/ef-live-release-gate/src/digest.rs` retains a local `fnv1a_64`
  implementation rather than re-exporting `ef_core::digest::fnv1a_64`.
- `ef-release-packager::packager` targets 6 `ReleaseTarget` entries (including
  Android APK and iOS IPA), while `ef-live-release-gate::packaging_gate` audits
  the 4-platform `BundleManifest` (`Platform::ALL`).

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-release-packager -p ef-live-release-gate -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-release-packager -p ef-live-release-gate --all-targets -- -D warnings`: pass (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-release-packager -p ef-live-release-gate --lib --tests`: pass (**106/106**)
  - `ef-live-release-gate`: **42/42** (0 unit + 3 g140 audit + 3 g140 qa + 5 g141 qa + 29 integration + 2 bounds)
  - `ef-release-packager`: **64/64** (0 unit + 4 cloud_distribution_manifest + 3 g140 audit + 3 g140 qa + 5 g141 qa + 29 g74 + 20 integration)
- Clean-room scan and `python3 scripts/check_wall.py`: recorded at commit time.
