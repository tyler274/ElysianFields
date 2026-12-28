# G144 Importer, Corpus Verifier, and pgwire Deep Audit

Scope: `ef-mtg-importer`, `ef-mtg-corpus-verifier`, and `ef-pgwire`.

## Findings and Targeted Fixes

1. **`ef-pgwire/src/config.rs` (`PgConnectionConfig::parse_url`)**
   - Changed empty username check from `user.is_empty()` to
     `user.trim().is_empty()` so whitespace-only usernames (e.g. `%20%20`) fail
     closed.
   - Upgraded NUL-only validation on `user`, `database`, and `application_name`
     to `char::is_control()` so raw and percent-decoded CRLF / C0 / C1 control
     characters (e.g. `%0a`, `%0d`, `%c2%85`) are rejected cleanly while
     keeping `password` non-NUL UTF-8 permissive.

2. **`ef-pgwire/src/crypto.rs` (`ScramSha256Client::process_server_first`)**
   - Rejected RFC 5802 mandatory extension attributes (`m=`) fail-closed
     instead of silently ignoring them.
   - Bounded decoded SCRAM salt length to `1..=1024` bytes to prevent
     pathological direct-caller allocations.

3. **Audit-clean crates**
   - `ef-mtg-importer`: `universal_import_bounds_and_sanitization` enforces
     `256 KiB` / `2_048`-line caps pre-allocation, strips control bytes and
     `<script>`/`<style>` blocks (including unclosed tags), caps commanders at
     `0..=2` with duplicate-key rejection, and reuses `ef_core::digest`.
   - `ef-mtg-corpus-verifier`: `coverage_and_permutation_gate` computes exact
     integer BPS coverage (`0..=10_000`), enforces missing-family and
     unresolved-violation gates fail-closed, and verifies all 24 4-seat
     bijections with canonical bag digest parity.

## Added QA Suites

- `crates/ef-pgwire/tests/g144_pgwire_audit_qa.rs`
- `crates/ef-mtg-importer/tests/g144_mtg_importer_audit_qa.rs`
- `crates/ef-mtg-corpus-verifier/tests/g144_corpus_verifier_audit_qa.rs`

## Verification

- `cargo fmt -p ef-mtg-importer -p ef-mtg-corpus-verifier -p ef-pgwire -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-importer -p ef-mtg-corpus-verifier -p ef-pgwire --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-mtg-importer -p ef-mtg-corpus-verifier -p ef-pgwire --lib --tests`: PASS (68/68: `ef-mtg-corpus-verifier` 27/27, `ef-mtg-importer` 23/23, `ef-pgwire` 18/18)
- `python3 scripts/check_wall.py`: PASS (3967 file(s) scanned, 0 violations)
- Clean-room and pure-ASCII scan: PASS (6 touched files clean; pre-existing unit test `sha256_matches_fips_180_4_vectors` in `ef-pgwire/src/crypto.rs` untouched)
