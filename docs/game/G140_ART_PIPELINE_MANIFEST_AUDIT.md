# G140 Art Pipeline Manifest Audit

Scope: `crates/ef-art-pipeline-manifest` (branch `feat/g140-art-pipeline-manifest-audit`, base `8e10a649`).

## Summary

Deep code, input-validation, boundary, and clean-room audit of all six source modules under `crates/ef-art-pipeline-manifest/src/`:

- `src/lib.rs` (44 lines)
- `src/gate.rs` (372 lines)
- `src/main.rs` (377 lines after fix)
- `src/manifest.rs` (845 lines after fix)
- `src/manifest_schema_and_slot_bounds.rs` (276 lines; zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/mcp.rs` (445 lines after fix)

All six modules declare `#![forbid(unsafe_code)]`, contain zero non-ASCII bytes, and reuse `ef_core::digest::{sha256, sha256_hex}` without duplicate hash helpers. Locked commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` remains enforced in both `manifest.rs` and `gate.rs`.

## Findings and Fixes

1. **ASCII control-character bypass in manifest text fields (`src/manifest.rs`)**:
   `check_clean_ascii_field` previously checked only `!value.is_ascii()`, allowing control bytes (`0x00..0x1f`, `0x7f`) inside `slot_id`, `prompt_ref_id`, and `commercial_fallback_id`. Added an explicit check rejecting bytes `b < 0x20 || b == 0x7f` with issue code `control_char_in_field`.
2. **Unenforced `MAX_MANIFEST_SLOT_CAP` in `LfsManifestV1::validate` (`src/manifest.rs`)**:
   `LfsManifestV1::validate` did not enforce the crate's `MAX_MANIFEST_SLOT_CAP` (`4_096`). Imported `MAX_MANIFEST_SLOT_CAP` from `manifest_schema_and_slot_bounds` and emitted `slot_cap_exceeded` on `<manifest>` when `self.entries.len() > MAX_MANIFEST_SLOT_CAP as usize`.
3. **Unbounded incoming MCP request line (`src/mcp.rs`)**:
   `MAX_MCP_PAYLOAD_BYTES` (`262_144`) was enforced only on serialized tool responses in `wrap_tool_payload`. Added the same byte-length guard on `trimmed` in `handle_json_line` before `serde_json::from_str`, returning `JSONRPC_INVALID_REQUEST` with `Value::Null` id.
4. **Unbounded CLI manifest file read (`src/main.rs`)**:
   `load_manifest` called `fs::read_to_string(path)` without checking file size first. Added `MAX_MANIFEST_FILE_BYTES` (`16 * 1024 * 1024`) and checked `fs::metadata(path)?.len()` before reading.

## Regression Tests Added

Added `crates/ef-art-pipeline-manifest/tests/g140_art_pipeline_manifest_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `control_chars_rejected_in_slot_prompt_and_fallback_fields`
- `validate_rejects_entries_above_max_manifest_slot_cap`
- `mcp_rejects_oversized_request_line_before_parsing`
- `locked_commercial_narrator_fallback_uuid_is_preserved` (verifies both clean fallback routing with the locked UUID and fail-closed `missing_narrator_fallback_uuid` rejection with a non-matching UUID)

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-art-pipeline-manifest -- --check`: PASS
- `cargo clippy -j 2 -p ef-art-pipeline-manifest --lib --bins --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-art-pipeline-manifest --lib --bins --test g140_art_pipeline_manifest_audit_tests --test g140_art_pipeline_manifest_qa_tests --test manifest_schema_and_slot_bounds_tests --test art_manifest_tests --offline --locked`: PASS (19/19: lib 0, bins 2, `art_manifest_tests` 7, `g140_art_pipeline_manifest_audit_tests` 4, `g140_art_pipeline_manifest_qa_tests` 3, `manifest_schema_and_slot_bounds_tests` 3)
- `python3 scripts/check_wall.py`: PASS (3334 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified.
- `src/main.rs` `FormatPointer --file` still reads the target asset bytes into memory so legitimate large LFS payloads are not artificially capped at `MAX_MANIFEST_FILE_BYTES`.
