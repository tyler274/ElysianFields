# G140.366 Audit: `ef-corpus-ingestor-bridge`

- Scope: `crates/ef-corpus-ingestor-bridge/src/` (branch `feat/g140-corpus-ingestor-bridge-audit` off `2b7fdc4c`)
- Dependencies / rules: zero `Cargo.toml` / `Cargo.lock` / rules edits; zero new duplicate hash helpers.

## Findings and Fixes

1. **Locator hardening & bounds (`crates/ef-corpus-ingestor-bridge/src/bundle.rs`)**
   - Added `MAX_LOCATOR_LEN = 1_024` and `MAX_SNAPSHOT_PAYLOAD_BYTES = 64 * 1024 * 1024` (re-exported from `lib.rs`).
   - Hardened `validate_offline_locator` to reject:
     - parent-directory path traversal segments (`..` split on `/` and `\`),
     - ASCII control bytes (`b < 0x20 || b == 0x7f`),
     - protocol-relative URLs (`//...`), arbitrary `<scheme>://` locators, and scheme-only network/data/file prefixes (`http:`, `https:`, `ftp:`, `ftps:`, `ws:`, `wss:`, `git:`, `ssh:`, `s3:`, `gs:`, `file:`, `data:`),
     - locators exceeding `MAX_LOCATOR_LEN`.
   - Scrubbed ASCII control bytes and capped echoed `uri` strings at 256 chars in `NetworkUriRejected`.
   - Relative local paths and absolute Unix local paths (e.g. `/var/cache/ef/xmage.json`) remain accepted.
2. **Payload size caps (`crates/ef-corpus-ingestor-bridge/src/bundle.rs`)**
   - Enforced `MAX_SNAPSHOT_PAYLOAD_BYTES` in `build_offline_bundle`, `verify_bundle_integrity` (both `entry.byte_len` and `bytes.len()` using `u64` comparisons to stay `wasm32`-safe), `stream_mtgjson_atomic_card_count`, and `parse_local_mtgjson_import`, failing closed with `IngestorBridgeError::ByteLengthMismatch`.
3. **Manifest header and aggregate integrity (`crates/ef-corpus-ingestor-bridge/src/bundle.rs`)**
   - Hardened `verify_bundle_integrity` to verify `bundle.schema_version == BUNDLE_SCHEMA_VERSION`, `bundle.offline_only == true`, `bundle.sources_present == bundle.entries.len()`, `entry.offline_verified == true`, and recomputed saturating sums for `total_bytes`, `total_records`, and `total_cards`, failing closed with `IngestorBridgeError::BundleDigestMismatch`.
4. **Monotonic diff guard (`crates/ef-corpus-ingestor-bridge/src/diff.rs`)**
   - Hardened `enforce_monotonic_diff` to require `report.monotonic_passed && report.next_card_count >= report.previous_card_count`, rejecting spoofed/inconsistent reports whose flag claims pass while card count regressed.
5. **Verified clean invariants**
   - Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
   - All 6 `src/*.rs` files are pure ASCII with zero `.unwrap()`, `.expect()`, `panic!`, `unsafe`, or restricted path/token leaks.
   - Zero-escape Kani harnesses in `src/ingest_batch_and_checksum_bounds.rs` remain intact.

## Tests Added

- `crates/ef-corpus-ingestor-bridge/tests/g140_corpus_ingestor_bridge_audit_tests.rs` (3 tests):
  - `locator_rejects_traversal_control_bytes_generic_schemes_and_overlong_paths`
  - `verify_bundle_integrity_rejects_tampered_headers_aggregates_and_oversized_entries`
  - `enforce_monotonic_diff_rejects_spoofed_pass_flag`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-corpus-ingestor-bridge -- --check`: PASS
- `cargo clippy -j 2 -p ef-corpus-ingestor-bridge --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 2.85s)
- `cargo test -j 2 -p ef-corpus-ingestor-bridge --lib --test g140_corpus_ingestor_bridge_audit_tests --test g140_corpus_ingestor_bridge_qa_tests --test ingest_batch_and_checksum_bounds_tests --test corpus_ingestor_bridge_tests --offline --locked`: PASS (28/28: lib 0/0 [0.00s], `corpus_ingestor_bridge_tests` 18/18 [0.04s], `g140_corpus_ingestor_bridge_audit_tests` 3/3 [0.00s], `g140_corpus_ingestor_bridge_qa_tests` 4/4 [0.03s], `ingest_batch_and_checksum_bounds_tests` 3/3 [0.00s]; build 7.69s)
- `python3 scripts/check_wall.py`: PASS (`3309 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
