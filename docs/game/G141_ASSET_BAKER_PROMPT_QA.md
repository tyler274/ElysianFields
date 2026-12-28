# G141 Asset Baker & Prompt Forge QA (`DAB-2947`)

Pure-offline QA verification for `crates/ef-asset-baker` and
`crates/ef-asset-prompt-forge` (test + doc only; zero runtime or `Cargo.*`
edits).

## Test Coverage Added

- `crates/ef-asset-baker/tests/g141_asset_baker_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `voicebox_commercial_gate_fails_closed_without_emitting_files`: cloned voice cue without fallback fails closed under `DistributionProfile::Commercial` with non-empty `blocked_commercial_stems` and without creating any output directory; succeeds deterministically under `DistributionProfile::NonCommercial` with matching `pack_hash` and `total_bytes`.
  - `sha256_format_and_manifest_fnv1a_digest_sensitivity`: exact 64-byte lowercase hex validation rejecting wrong lengths (`0`, `63`, `65`) and invalid bytes (`g`, `G`, `F`, space, `-`, `_`, `z`), plus FNV-1a digest sensitivity across `asset_id`, `sha256_hex`, `byte_size`, and trailing `lod_tris`.
  - `lod_chain_edge_cases_and_manifest_global_cap_enforced`: monotonic non-increasing LOD chains including equal/zero trailing levels, ceiling and length rejections, global `MAX_MANIFEST_TOTAL_BYTES` enforcement even when caller passes `cap = u64::MAX`, and `validate_manifest_entries` failure paths.
- `crates/ef-asset-prompt-forge/tests/g141_asset_prompt_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `lifecycle_registry_enforces_commercial_gate_and_sha256_integrity`: empty `asset_id`/`prompt_pack_id`/duplicate registration rejections, invalid `TemporaryMirror -> CleanRoomFinal` jump, `Dev` vs `Commercial` gate behavior, candidate rejection revert, uppercase SHA-256 rejection, mirror-ref clearing on finalize, and lingering `temporary_source_ref` blocking `Commercial`.
  - `commercial_replacement_pack_rejects_licensing_uuid_and_spoiler_tampering`: canonical 12-entry pack passes; rejects `non_commercial_only: true`, `commercial_safe: false`, wrong narrator fallback UUID, trademark phrase, and empty prompt.
  - `prompt_generation_rejects_malformed_specs_and_is_byte_deterministic`: repeated `generate_prompt_pack` produces identical `determinism_digest`, JSON, and pure-ASCII Markdown; rejects `DomainMismatch`, invalid music loop range, `NaN` `target_lufs`, and invalid narrator fallback UUID.

## Real Non-Blocking DRY Notes

1. `crates/ef-asset-prompt-forge/src/lifecycle.rs::is_valid_sha256_hex` duplicates the 64-char lowercase hex check in `crates/ef-asset-baker/src/asset_hash_and_lod_manifest_bounds.rs::validate_sha256_lower_hex`.
2. `crates/ef-asset-baker/src/pipeline.rs` and `crates/ef-asset-baker/src/voicebox_baker.rs` still define local `FNV_OFFSET_BASIS` constants alongside `ef_core::digest::fnv1a_64_update`.

## Verified Offline Gates

- `cargo fmt -p ef-asset-baker -p ef-asset-prompt-forge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-asset-baker -p ef-asset-prompt-forge --all-targets -- -D warnings`: PASS (0 warnings, 0.61s)
- `cargo test -j 2 --offline --locked -p ef-asset-baker -p ef-asset-prompt-forge --lib --tests`: PASS (`45/45`)
  - `ef-asset-baker`: `16/16` (`lib` 0, `asset_baker` 6, `asset_hash_and_lod_manifest_bounds_tests` 2, `g140_asset_baker_audit_tests` 2, `g140_asset_baker_qa_tests` 3, `g141_asset_baker_qa` 3)
  - `ef-asset-prompt-forge`: `29/29` (`lib` 0, `main` 0, `commercial_replacement_pack_tests` 2, `commercial_replacement_parity_audit_tests` 2, `g140_asset_prompt_forge_audit_tests` 3, `g140_asset_prompt_forge_qa_tests` 3, `g141_asset_prompt_qa` 3, `pack_v1_tests` 5, `pack_v2_tests` 4, `prompt_forge_tests` 7)
