# G140 Migration Rollback Atomicity Fix

## Root Cause

In `crates/ef-migration-rehearsal/src/shadow_and_handoff.rs`, `execute_clean_rollback`
previously rotated `DomainWriterFence` and cleared/overwrote `active_state_bytes` with
`snapshot.canonical_state_bytes` before verifying `sha256_hex(...) == snapshot.state_sha256`.
When given a corrupted or tampered rollback snapshot, the call returned
`Err(RehearsalError::RollbackVerificationFailed)` only after mutating live state bytes and
fencing out the active writer.

## Fix

- `crates/ef-migration-rehearsal/src/shadow_and_handoff.rs`: compute and compare
  `sha256_hex(&snapshot.canonical_state_bytes)` against `snapshot.state_sha256` before calling
  `fence.acquire_exclusive(...)` or mutating `active_state_bytes`.
- `crates/ef-migration-rehearsal/tests/g140_migration_rehearsal_qa_tests.rs`: tightened
  `rollback_checksum_failure_shadow_mode_and_live_cutover_audit_behave_deterministically` to
  assert both `active_bytes == b"candidate-live-bytes"` and
  `fence.verify_writer(&candidate_lease).is_ok()` on checksum mismatch.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-migration-rehearsal -- --check`
- `cargo clippy -j 2 -p ef-migration-rehearsal --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-migration-rehearsal --offline --locked`
- `cargo test -j 2 -p ef-migration-rehearsal --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
