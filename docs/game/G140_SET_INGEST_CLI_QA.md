# G140 Set Ingest CLI QA Report

## Scope

- Crate: `ef-set-ingest-cli`
- Owned test file: `crates/ef-set-ingest-cli/tests/g140_set_ingest_cli_qa_tests.rs`
- Owned doc file: `docs/game/G140_SET_INGEST_CLI_QA.md`
- Source edits: none

## Verified Invariants

1. **Plan, Batch Config, and Checkpoint Validation**
   - Verified empty/whitespace `plan_id` rejection and non-finite/out-of-range ratchet floor rejection (`-0.1`, `100.1`, `NaN`, `+Inf`, `-Inf`) across both `MultiSetIngestPlan::new` and `IngestBatchConfig`.
   - Verified empty plans are immediately complete and execute cleanly as a no-op with `aggregate_coverage_pct == 100.0`.
   - Verified `record_progress` rejects out-of-bounds `set_index`, non-finite coverage, `cards_processed > cards_total`, `Pending` with non-zero progress, `Completed` below `cards_total`, and `Completed` below the ratchet floor.
   - Verified `validate()` rejects tampered `completed_count`, tampered `resume_from_index`, and out-of-order `InProgress` checkpoints.
2. **Manifest Caps, Collector Bounds, and Accounting Overflow Safety**
   - Verified `clamp_manifest_entry_cap_pure` at `(0, 0)`, `(u32::MAX, 0)`, and `(u32::MAX, u32::MAX)`.
   - Verified `validate_collector_number_pure` and `ingest_manifest_entries_bounded` accept exact `MAX_SET_COLLECTOR_TOTAL` and `MAX_MANIFEST_ENTRIES_CAP` and reject zero or cap+1.
   - Verified secondary `checked_add` overflow in `check_ingest_accounting_pure` returns `false`, duplicate IDs with out-of-range collector numbers count as `rejected`, and `IngestManifestEntry`, `IngestManifestSummary`, and `SetIngestBoundsError` round-trip via JSON.
3. **Offline Set Ingestion, Slug Sanitization, and Deterministic Digests**
   - Verified canonical `-0.0 == +0.0` digest stability for both `SetIngestCheckpoint::compute_digest()` and `MultiSetIngestPlan::plan_hash()`, and verified `plan_hash()` sensitivity to `plan_id`.
   - Verified leading-dash/whitespace/slash set codes (`"-lead/dash set"`) sanitize safely under `verify_lfs_delta: true`.
   - Verified sets larger than the showcase batch (`cards_total = 25`) exercise the offline synthetic corpus path cleanly without network access.
   - Verified repeated `run_multi_set_ingest_showcase()` calls return identical `report_hash` and totals.

## Notes

- **CLI Surface**: `ef-set-ingest-cli` currently exposes library orchestration and configuration structs (`IngestBatchConfig`, `MultiSetIngestPlan`, `SetIngestCheckpoint`) rather than a `clap` binary `main.rs`; all batch flag validation occurs through `validate_config`, `MultiSetIngestPlan::validate`, and `ingest_manifest_entries_bounded`.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-set-ingest-cli -- --check`
- `cargo clippy -j 2 -p ef-set-ingest-cli --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown --lib -p ef-set-ingest-cli --offline --locked`
- `cargo test -j 2 -p ef-set-ingest-cli --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
