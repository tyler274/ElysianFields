# G140 Migration Rehearsal QA Report

## Scope

- Crate: `ef-migration-rehearsal`
- Owned test file: `crates/ef-migration-rehearsal/tests/g140_migration_rehearsal_qa_tests.rs`
- Owned doc file: `docs/game/G140_MIGRATION_REHEARSAL_QA.md`
- Source edits: none

## Verified Invariants

1. **Schema Migration Step State Machine, Bounds, and Conservation**
   - Verified `MigrationStepState::new` rejects versions `0`, `MAX_SCHEMA_VERSION + 1`, and
     `u32::MAX` with `SchemaVersionOutOfBounds`.
   - Verified `is_strictly_monotonic_schema_step_pure`, `apply_or_rollback_version_pure`, and
     `check_row_conservation_pure` including `MAX_REHEARSAL_ROWS` exact boundaries and
     `u64::MAX` overflow rejection.
   - Verified full state transitions (`Idle -> Applying -> RolledBack -> Applying -> Committed`),
     invalid-phase rejections, re-entrant `begin_step` rejection, row-conservation mismatch
     rejection, JSON round-trip determinism, and `MIGRATION_BOUNDS_KANI_HARNESS_COUNT == 2`.
2. **Logical Export Determinism, Writer Fencing, and Manifest Parity**
   - Verified `build_468_patient_logical_export` produces deterministic 64-hex ASCII SHA-256
     manifest digests and identical total resource row counts across repeated calls.
   - Verified `run_fenced_logical_import` rejects stale per-domain leases with
     `RehearsalError::SplitBrainWriteRejected` and zero partial commits.
   - Verified `verify_migration_parity` fails closed with `RehearsalError::ChecksumMismatch` on a
     tampered manifest digest.
3. **Rollback Checksum Rejection and Shadow/Live Effect Auditing**
   - Verified `execute_clean_rollback` fails closed with
     `RehearsalError::RollbackVerificationFailed` when `CutoverRollbackSnapshot::state_sha256`
     does not match restored bytes.
   - Verified `OutboundEffectSink` dispatches under `LiveCutover` and suppresses 100% of outbound
     effects under `ShadowZeroOutbound`, and `ShadowDiffAudit::compare` flags payload-only
     divergences even when HTTP status codes match.

## Notes

- In `execute_clean_rollback` (`src/shadow_and_handoff.rs`), `active_state_bytes` is cleared and
  overwritten with `snapshot.canonical_state_bytes` before verifying `restored_sha256 ==
  snapshot.state_sha256`; pre-validating `sha256_hex(&snapshot.canonical_state_bytes)` before
  mutating `active_state_bytes` and rotating `DomainWriterFence` would make tampered-snapshot
  rejection fully atomic.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-migration-rehearsal -- --check`
- `cargo clippy -j 2 -p ef-migration-rehearsal --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-migration-rehearsal --offline --locked`
- `cargo test -j 2 -p ef-migration-rehearsal --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
