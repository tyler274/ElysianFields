# G143.21 Importer, Corpus Verifier, and pgwire QA

## Scope
Wave `G143.21` audits FIPS 180-4 SHA-256 / FNV-1a delegation, malformed input
and frame fail-closed handling, and deterministic outputs across
`ef-mtg-importer`, `ef-mtg-corpus-verifier`, and `ef-pgwire` with zero
`Cargo.toml` / `Cargo.lock` edits.

## Digest Delegation Audit
- `crates/ef-mtg-importer/src/lfs_pack.rs`: `sha256_hex` re-exports
  `ef_core::digest::sha256_hex` (zero duplicated FIPS loop).
  - `universal_import_bounds_and_sanitization.rs` uses `ef_core::digest::fnv1a_64`.
  - Non-blocking note: `crates/ef-mtg-importer/src/hash.rs` retains a small
    `pub(crate) struct Fnv1a64` helper (left untouched as outside this wave's
    FIPS SHA-256 audit scope).
- `crates/ef-mtg-corpus-verifier/src/coverage.rs`: re-exports both
  `ef_core::digest::fnv1a_64` and `ef_core::digest::sha256_hex` directly.
- `crates/ef-pgwire/src/crypto.rs`: `sha256` re-exports
  `ef_core::digest::sha256`, backing `hmac_sha256`, `pbkdf2_hmac_sha256`, and
  `ScramSha256Client`.

## Added Tests
- `crates/ef-mtg-importer/tests/g143_importer_digest_qa.rs`
- `crates/ef-mtg-corpus-verifier/tests/g143_corpus_verifier_digest_qa.rs`
- `crates/ef-pgwire/tests/g143_pgwire_digest_protocol_qa.rs`

## Notes
- No blocking defects uncovered in audited paths.

## Verification
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-mtg-importer -p ef-mtg-corpus-verifier -p ef-pgwire -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-mtg-importer -p ef-mtg-corpus-verifier -p ef-pgwire --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-mtg-importer -p ef-mtg-corpus-verifier -p ef-pgwire --lib --tests`: PASS (62/62)
    - `ef-mtg-corpus-verifier`: 25/25 (lib 0, bin `ef_corpus_cli` 1, `corpus_verifier_tests` 7, `coverage_and_permutation_gate_tests` 3, `cr_corner_cases_tests` 6, `g140_mtg_corpus_verifier_audit_tests` 3, `g140_mtg_corpus_verifier_qa_tests` 3, `g143_corpus_verifier_digest_qa` 2)
    - `ef-mtg-importer`: 21/21 (lib 0, `g140_mtg_importer_audit_tests` 3, `g140_mtg_importer_qa_tests` 3, `g141_mtg_importer_qa` 2, `g143_importer_digest_qa` 2, `importer_pipeline` 7, `universal_import_bounds_and_sanitization_tests` 4)
    - `ef-pgwire`: 16/16 (lib 7, `g140_pgwire_audit_tests` 4, `g143_pgwire_digest_protocol_qa` 2, `live_postgres18_durability` 3)
  - `python3 scripts/check_wall.py`: PASS (3744 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 4 added files)
