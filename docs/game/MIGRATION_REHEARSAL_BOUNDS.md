# Migration Rehearsal Step and Rollback Bounds

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-migration-rehearsal/src/migration_step_and_rollback_bounds.rs`.

## Invariants

- **Strictly monotonic schema stepping**: `is_strictly_monotonic_schema_step_pure` enforces `1 <= from_version < to_version <= 1_000`. Non-monotonic steps fail closed leaving `current_version` untouched.
- **Reversible rollback**: `apply_or_rollback_version_pure` and `MigrationStepState::rollback_step` restore the exact `prior_version` snapshot on failure and clear in-flight row counters.
- **Exact row conservation**: `check_row_conservation_pure` enforces `migrated + skipped == total <= MAX_REHEARSAL_ROWS` (`10_000_000`) using overflow-checked `u64` addition.

## Proof Harnesses

- `kani_migration_monotonic_step_and_rollback_exact` (unconditional, zero assumption escapes)
- `kani_rehearsal_row_count_conservation_exact` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-migration-rehearsal -- --check`
- `cargo clippy -j 2 -p ef-migration-rehearsal --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-migration-rehearsal --offline --locked`
- `cargo test -j 2 -p ef-migration-rehearsal --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
