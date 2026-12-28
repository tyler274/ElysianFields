# G140 Deep Audit: `ef-clinic-workflows`

## Scope

Deep security, bounds, overflow/underflow, determinism, pure-ASCII, and
clean-room audit of `crates/ef-clinic-workflows` (`#![forbid(unsafe_code)]`,
Curie Clinic M3 Increment 1 workflows: Today queue, message matching, reply
drafting/withholding, patient memory & rounds, and multi-format EHR/channel
adapters).

Audited files:
- `crates/ef-clinic-workflows/src/lib.rs`
- `crates/ef-clinic-workflows/src/ehr_channels.rs`
- `crates/ef-clinic-workflows/src/matching.rs`
- `crates/ef-clinic-workflows/src/memory.rs`
- `crates/ef-clinic-workflows/src/replies.rs`
- `crates/ef-clinic-workflows/src/today.rs`

## Findings and Fixes

1. **Crate-root `#![forbid(unsafe_code)]` (`src/lib.rs`)**:
   - Added `#![forbid(unsafe_code)]` at the crate root.

2. **SSRF hardening in `validate_shlink_payload` and `is_same_origin_bundle_next` (`src/ehr_channels.rs`)**:
   - Added `is_non_public_shlink_host` rejecting `localhost`, `*.localhost`,
     trailing-dot loopback, `127.*`, `0.*`, `10.*`, `192.168.*`, `169.254.*`,
     `172.16.0.0/12`, `100.64.0.0/10`, multicast/broadcast, and IPv6
     loopback/unspecified/ULA/link-local/IPv4-mapped non-public addresses.
   - Rejected `@` userinfo smuggling, backslashes, and ASCII control bytes in
     both `validate_shlink_payload` and `is_same_origin_bundle_next`, and split
     authorities on `['/', '?', '#']`.

3. **Multibyte HL7 MSH panic and PKCE verifier validation (`src/ehr_channels.rs`)**:
   - Fixed `ingest_hl7_v2_message` checking UTF-8 byte length (`msh.len() < 8`)
     instead of Unicode scalar count (`msh_chars.len() < 8`) before indexing
     `msh_chars[3..=7]`, preventing out-of-bounds panics on short multibyte
     MSH headers.
   - Tightened `build_smart_authorize_request` to enforce RFC 7636 PKCE verifier
     bounds and charset (`43..=128` unreserved ASCII `[A-Za-z0-9._~-]`).
   - Switched `section_idx` and `hl7` segment index formatting to
     `saturating_add(1)`.

4. **Atomic reply review validation (`src/replies.rs`)**:
   - Moved `contains_internal_citation_markup` validation ahead of
     `conv.flagged_concern` mutation in `MessageReplyEngine::complete_review`
     so rejected drafts leave conversation state unchanged.

5. **Pure-ASCII `src/` hygiene (`src/ehr_channels.rs`, `src/matching.rs`)**:
   - Replaced 5 non-ASCII section signs (`U+00A7`) in doc comments with ASCII
     `sec.` so all 6 `src/*.rs` files are strictly pure ASCII. Existing
     `tests/m3_inc1_scenarios.rs` was left untouched.

## Regression Tests Added

Added `crates/ef-clinic-workflows/tests/g140_clinic_workflows_audit_tests.rs`
(5 tests, `#![forbid(unsafe_code)]`, pure ASCII):
- `shlink_rejects_userinfo_private_ranges_and_ipv6_mapped_loopback`
- `same_origin_bundle_next_blocks_userinfo_backslash_and_query_smuggling`
- `ingest_hl7_rejects_short_multibyte_msh_without_panicking`
- `smart_authorize_enforces_rfc7636_pkce_verifier_bounds_and_charset`
- `complete_review_rejects_internal_markup_atomically_without_setting_concern`

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-clinic-workflows -- --check`: PASS
- `cargo clippy -j 2 -p ef-clinic-workflows --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p ef-clinic-workflows --lib --tests --offline --locked`: PASS (10/10 total: 0 lib, 5 `g140_clinic_workflows_audit_tests`, 5 `m3_inc1_scenarios`)
- `python3 scripts/check_wall.py`: PASS (3503 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Direct External Deps: 0`, `Merge Candidates: 0`)
- Pure-ASCII and clean-room scan across all `src/*.rs`, new audit test, and audit doc: PASS
