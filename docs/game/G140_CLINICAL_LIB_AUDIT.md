# G140 Audit Report: `ef-clinical-lib`

## Scope

- Crate: `crates/ef-clinical-lib`
- Branch: `feat/g140-ef-clinical-lib-audit`
- Source files inspected in full:
  - `crates/ef-clinical-lib/src/lib.rs`
  - `crates/ef-clinical-lib/src/hash.rs`
  - `crates/ef-clinical-lib/src/guardrails.rs`
  - `crates/ef-clinical-lib/src/nightly.rs`
  - `crates/ef-clinical-lib/src/pubmed.rs`
- Added regression test:
  - `crates/ef-clinical-lib/tests/g140_clinical_lib_audit_tests.rs`

## Findings and Remediations

1. **HIGH - Missing crate-root `#![forbid(unsafe_code)]` (`src/lib.rs`)**
   - Added `#![forbid(unsafe_code)]` at crate root.

2. **HIGH - Delimiter-ambiguous skill package digest (`src/guardrails.rs`)**
   - `compute_package_digest` concatenated `name\0desc\0path=body\n`, allowing distinct resource maps (e.g., `r1="1\nr2=2"` vs `r1="1", r2="2"`) to collide on the exact same SHA-256 digest.
   - **Fix**: Switched to unambiguous `u64` little-endian length-prefixed framing for skill count, name, description, resource count, path, and body. Added regression test `frozen_skill_package_digest_is_collision_resistant_across_delimiters`.

3. **HIGH - Dot, drive-prefix, and percent-encoded traversal gaps (`src/guardrails.rs`, `src/nightly.rs`)**
   - `validate_safe_skill_segment`, `validate_safe_resource_path`, and `CandidateVersionId::new` did not reject `.` segments, empty `//` segments, Windows drive prefixes (`C:...`), control/whitespace bytes in version IDs, or case-insensitive `%2e`/`%2f`/`%5c` encodings.
   - **Fix**: Hardened all three validators fail-closed. Added regression test `skill_view_and_candidate_version_reject_encoded_and_dot_traversals`.

4. **MEDIUM - Unbounded rate-limiter history and raw counter increments (`src/pubmed.rs`, `src/nightly.rs`)**
   - Added `MAX_GRANTED_START_HISTORY = 4_096` with oldest-entry eviction in `SharedPubMedRateLimiter::acquire_start_ms`, and switched `db_writes_by_run` increments in `nightly.rs` to `saturating_add(1)`.

5. **LOW - Non-ASCII doc comments (`src/guardrails.rs`, `src/pubmed.rs`)**
   - Replaced 3 section signs (`U+00A7`) in `guardrails.rs` with `sec.` and 1 em dash (`U+2014`) in `pubmed.rs` with `-`. All 5 `src/*.rs` files are now pure ASCII.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-clinical-lib -- --check`
- `cargo clippy -j 2 -p ef-clinical-lib --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-clinical-lib --lib --tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room and pure-ASCII scan across all scoped source, test, and doc files.
