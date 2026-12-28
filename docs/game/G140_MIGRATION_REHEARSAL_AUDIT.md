# G140 Audit Report: `ef-migration-rehearsal`

## Scope

Audited all 5 source files under `crates/ef-migration-rehearsal/src/`:

- `lib.rs`
- `export_import.rs`
- `migration_step_and_rollback_bounds.rs`
- `privacy_replay.rs`
- `shadow_and_handoff.rs`

Baseline invariants verified: `#![forbid(unsafe_code)]` at crate root, zero floating-point arithmetic, zero `unsafe` blocks, zero `unwrap()`/`expect()` calls in production `src/*.rs`, and both zero-escape Kani proof harnesses in `migration_step_and_rollback_bounds.rs` preserved intact.

## Findings and Remediations

1. **HIGH -- Unvalidated manifest digest and duplicate keys prior to import (`export_import.rs`)**
   - Issue: `run_fenced_logical_import` mutated target stores and checkpoints per record without first checking for duplicate `patient_key` entries or verifying `bundle.manifest_sha256`. A tampered, reordered, or duplicated export bundle could leave partial writes in Clinic, Mobile, and Connected Care stores.
   - Fix: Added an atomic pre-validation pass in `run_fenced_logical_import` verifying unique `patient_key`s, per-record `bundle_sha256` digests, and `bundle.manifest_sha256` before incrementing `resume_cycles` or mutating stores.

2. **MEDIUM -- Missing per-record `imported_checksums` check in parity verification (`export_import.rs`)**
   - Issue: `verify_migration_parity` checked `target.imported_checksums.len() == COHORT_TOTAL_PATIENTS` without rejecting duplicate bundle keys, checking `imported_checksums.len() == bundle.records.len()`, or confirming each recorded checksum matched `rec.bundle_sha256`.
   - Fix: Added duplicate-key rejection, per-record `target.imported_checksums` equality checks, and `target.imported_checksums.len() == bundle.records.len()` verification.

3. **MEDIUM -- `parse_yyyy_mm_dd` accepted trailing segments (`export_import.rs`)**
   - Issue: `parse_yyyy_mm_dd` consumed only the first three hyphen-delimited fields, silently ignoring trailing garbage such as `"1985-05-12-99"`.
   - Fix: Rejected any input where `parts.next().is_some()`.

4. **MEDIUM -- Deserialized tampered `MigrationStepState` bypassed commit/rollback bounds (`migration_step_and_rollback_bounds.rs`)**
   - Issue: `commit_step` discarded the boolean returned by `apply_or_rollback_version_pure`, allowing a deserialized non-monotonic `Applying` state (`current_version > target_version`) to report `Ok` and transition to `Committed`. `rollback_step` also did not verify `prior_version` stayed within `MIN_SCHEMA_VERSION..=MAX_SCHEMA_VERSION`.
   - Fix: Checked the `committed` flag in `commit_step` (returning `InvalidSchemaStep`) and validated `prior_version` range in `rollback_step` (returning `SchemaVersionOutOfBounds`).

5. **MEDIUM -- Library panics via `assert!`/`assert_eq!` (`privacy_replay.rs`, `shadow_and_handoff.rs`)**
   - Issue: `rehearse_deletion_and_restore_replay` and `rehearse_pending_job_drain_and_handoff` used 5 `assert!`/`assert_eq!` macros in production library code.
   - Fix: Replaced all 5 with fail-closed `Err(RehearsalError::DomainFailure { .. })` returns.

6. **LOW -- Non-ASCII em-dash in `export_import.rs`**
   - Issue: Line 336 contained a literal `U+2014` em-dash in `"Logical Export Bundle"` title formatting.
   - Fix: Replaced with ASCII `-`; all 5 `src/*.rs` files are now strictly pure ASCII.

Note: `DomainWriterFence::acquire_exclusive` uses `saturating_add(1)` on `u64` epoch; unreachable in practical execution (`2^64` lease rotations), left intact to preserve the existing method signature.

## Verification

Added regression suite `crates/ef-migration-rehearsal/tests/g140_migration_rehearsal_audit_tests.rs` (4 tests) and verified offline with `cargo fmt --check`, `cargo clippy --lib --tests --offline --locked -- -D warnings`, `cargo test --lib --tests --offline --locked`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`, and clean-room ASCII scans.
