# G140 Deep Audit: `ef-pgwire`

Ticket: `DAB-2889` (`[G140.551]`)
Branch: `feat/g140-ef-pgwire-audit` (off `f11ddf39`)
Crate: `crates/ef-pgwire`

## Scope

Full security, bounds, overflow/underflow, determinism, `#![forbid(unsafe_code)]`, pure-ASCII, and clean-room audit of all 7 source files in `crates/ef-pgwire/src/`:

- `lib.rs`, `error.rs`, `config.rs`, `crypto.rs`, `protocol.rs`, `client.rs`, `types.rs`.

No edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or any other crate. Zero external dependencies were added. `ef_core::digest::sha256` reuse remains intact.

## Findings and Targeted Fixes

1. **Missing crate-root `#![forbid(unsafe_code)]` (HIGH)** - `src/lib.rs`
   - Added crate-root `#![forbid(unsafe_code)]`.
2. **Unbounded backend frame allocation DoS and IPv6 literal connect bug (HIGH)** - `src/client.rs`, `src/protocol.rs`
   - `PgClient::read_message` previously allocated `vec![0u8; (total_len - 4) as usize]` directly from the server-supplied 32-bit length header, allowing a malicious/corrupted server sending `u32::MAX` to trigger an immediate ~4 GiB allocation panic.
   - Added `MAX_BACKEND_FRAME_BYTES = 64 MiB` and `protocol::validate_backend_frame_len(total_len)` enforcing `4..=MAX_BACKEND_FRAME_BYTES` before buffer allocation.
   - Bracketed IPv6 literal hosts (`[::1]:5432`) in `PgClient::connect` instead of producing invalid `::1:5432`.
3. **Wire decoder pre-allocation caps and SQL NUL injection guard (HIGH)** - `src/protocol.rs`
   - Capped `Vec::with_capacity` in `decode_row_description` (`count.min(cur.len() / 19)`) and `decode_data_row` (`count.min(cur.len() / 4)`) so hostile 2-byte payloads declaring `u16::MAX` columns do not pre-allocate megabytes before failing truncation checks.
   - Rejected embedded `\0` bytes in `encode_extended_query_pipeline` prior to C-string encoding.
4. **URL percent-decoded NUL smuggling, control-char host, and port 0 guards (HIGH)** - `src/config.rs`
   - Rejected NUL bytes (`\0` / `%00`) in `user`, `password`, `database`, and `application_name` after percent-decoding to block startup-message parameter smuggling.
   - Rejected whitespace and control characters in `host` and rejected `port == 0`.
   - Switched `i + 2 >= bytes.len()` in `percent_decode` to `i.saturating_add(2) >= bytes.len()`.
5. **SCRAM-SHA-256 strictness and credential zeroization (HIGH)** - `src/crypto.rs`
   - Rejected duplicate `r=`, `s=`, and `i=` attributes in `server-first-message` and duplicate `v=` in `server-final-message`.
   - Enforced printable ASCII non-comma nonce characters (`0x21..=0x7e`), non-empty salt, and pure ASCII-digit iteration counts (rejecting `+4096`).
   - Added safe `Drop` implementation on `ScramSha256Client` zeroizing `password` and `expected_server_sig` in memory via `fill(0)` + `std::hint::black_box`.
6. **Capacity overflow and pure-ASCII cleanup (LOW)** - `src/types.rs`, `src/client.rs`
   - Switched `String::with_capacity(2 + bytes.len() * 2)` in `PgParam::Bytes` to saturating arithmetic.
   - Replaced 4 `U+2014` em dashes (3 in `client.rs`, 1 in `types.rs`) with ASCII `-`, making all 7 `src/*.rs` files 100% pure ASCII.

## Regression Tests Added

Added `crates/ef-pgwire/tests/g140_pgwire_audit_tests.rs` (4 tests, `#![forbid(unsafe_code)]`):

- `parse_url_rejects_nul_control_chars_and_port_zero`
- `protocol_frame_len_bounds_and_truncated_counts_fail_closed`
- `scram_rejects_duplicate_fields_empty_salt_bad_iter_and_non_printable_nonce`
- `client_rejects_oversized_frame_header_from_mock_loopback_server`

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-pgwire -- --check`: PASS
- `cargo clippy -j 2 -p ef-pgwire --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-pgwire --lib --tests --offline --locked`: PASS (`14/14`: lib 7, `g140_pgwire_audit_tests` 4, `live_postgres18_durability` 3 skipped cleanly offline)
- `python3 scripts/check_wall.py`: PASS (`3496 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`DRY Ratchet: PASS`, `Merge Candidates (0)`, `Direct External Deps: 0`, `fnv1a_fn=93`, `sha256_fn=17`, `splitmix64_struct=9`, `decklist_visibility_enum=2`)
- Clean-room & pure-ASCII scan: PASS (0 non-ASCII, 0 host paths, 0 proof assumption escapes, 0 ticket IDs in `crates/`, 0 gated v4.x tokens, 0 attribution markers).
