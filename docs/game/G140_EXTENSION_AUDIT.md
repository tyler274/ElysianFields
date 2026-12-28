# G140 Extension Audit

Scope: `crates/ef-extension` (branch `feat/g140-extension-audit`, base `70f8b3cc`).

## Summary

Deep code, URL/IPC smuggling, CSP, redaction-depth, and clean-room audit of all seven source modules under `crates/ef-extension/src/`:

- `src/extension_manifest_and_quota_bounds.rs` (430 lines; 2 zero-escape `#[cfg(kani)]` harnesses untouched)
- `src/jobs.rs` (163 lines after fix)
- `src/lib.rs` (40 lines after fix)
- `src/manifest.rs` (434 lines after fix)
- `src/redaction.rs` (333 lines after fix)
- `src/session.rs` (184 lines after fix)
- `src/sha256.rs` (24 lines; re-exports `ef_core::digest::{sha256, sha256_hex}`)

Crate-root `#![forbid(unsafe_code)]` is enabled, all seven `src/*.rs` files are strictly pure ASCII with zero `.unwrap()`, `.expect()`, `panic!`, or `unsafe`, and both zero-escape `#[cfg(kani)]` harnesses in `extension_manifest_and_quota_bounds.rs` remain untouched.

## Findings and Fixes

1. **Missing crate-root `#![forbid(unsafe_code)]` (`src/lib.rs`)**:
   Added `#![forbid(unsafe_code)]` at crate root.
2. **Additional URL/scheme/BiDi smuggling gaps (`src/jobs.rs`)**:
   `validate_identifier_value` previously blocked `http:`, `https:`, `javascript:`, `data:`, `://`, `//`, `..`, `\`, `?`, `#`, and control chars, but missed `file:`, `ftp:`, `ws:`, `wss:`, `vbscript:`, `%` (percent-encoded traversal), and Unicode zero-width / BiDi spoofing characters (`\u{200B}..=\u{200F}`, `\u{202A}..=\u{202E}`, `\u{2066}..=\u{2069}`, `\u{FEFF}`). Added explicit checks via `is_forbidden_id_char`.
3. **Unbounded recursion in redaction and JSON canonicalization (`src/redaction.rs`)**:
   `redact_value` and `canonicalize_json` recursed without a depth cap, risking stack overflow on deeply nested JSON payloads. Added `MAX_REDACTION_DEPTH = 64`: `redact_value` replaces deeper subtrees with `Value::Null` and records `<max_depth_exceeded>` in `stripped_field_paths`, and `canonicalize_json_inner` emits `"null"` beyond the cap. Switched `redacted_strings` increment to `saturating_add(1)`.
4. **CSP scheme gaps and manifest read cap (`src/manifest.rs`)**:
   Extended `validate_mv3_csp` forbidden scheme checks to include `ws:`, `wss:`, `data:`, and `blob:`. Added `MAX_MANIFEST_JSON_BYTES` (`1 MiB`) metadata check before `fs::read_to_string(&manifest_path)` and switched `popup_total_bytes` accumulation to `saturating_add`.
5. **Non-ASCII em-dashes in doc comments (`src/session.rs`)**:
   Replaced both literal `U+2014` em-dashes with ASCII `-`.

## Regression Tests Added

Added `crates/ef-extension/tests/g140_extension_audit_tests.rs` (`#![forbid(unsafe_code)]`) covering:

- `leased_job_rejects_extra_schemes_percent_encoding_and_bidi_chars`
- `redaction_and_canonicalization_cap_deep_nesting`

## Verification Gates (Offline, Locked)

All commands executed inside `nix develop` with `CARGO_BUILD_JOBS=2`:

- `cargo fmt -p ef-extension -- --check`: PASS
- `cargo clippy -j 2 -p ef-extension --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.91s)
- `cargo test -j 2 -p ef-extension --lib --tests --offline --locked`: PASS (13/13: lib 1, `extension_manifest_and_quota_bounds_tests` 4, `g140_extension_audit_tests` 2, `scn_m3_0017_extension` 6)
- `python3 scripts/check_wall.py`: PASS (3380 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `Direct External Deps=0`, `Merge Candidates=0`)

## Out-of-Scope Notes

- `Cargo.toml`, `Cargo.lock`, and rules assets were not modified. No new duplicate hash or PRNG helpers were added.
