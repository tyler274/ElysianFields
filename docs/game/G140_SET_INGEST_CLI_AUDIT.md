# G140 Audit Report: `ef-set-ingest-cli`

## Scope

- Crate: `crates/ef-set-ingest-cli`
- Branch: `feat/g140-set-ingest-cli-audit` (off `25318374`)
- Source files audited in full (1,669 lines):
  - `src/checkpoint.rs` (456 lines)
  - `src/lib.rs` (384 lines) - `#![forbid(unsafe_code)]`
  - `src/manifest_entry_and_collector_bounds.rs` (217 lines) - 2 zero-escape `#[kani::proof]` harnesses untouched
  - `src/orchestrator.rs` (612 lines)

## Findings and Fixes

1. **Unbounded `cards_total` OOM panic and unchecked slice indexing (`src/orchestrator.rs`)**
   - `run_multi_set_ingest_plan` forwarded `checkpoint.cards_total` directly into `build_offline_set_import`, calling `Vec::with_capacity(cards_total)` without enforcing `MAX_SET_COLLECTOR_TOTAL` (allowing `usize::MAX` to trigger an immediate OOM panic).
   - Added an explicit `cards_total <= MAX_SET_COLLECTOR_TOTAL` fail-closed check returning `IngestError::InvalidPlan`.
   - Replaced direct slice indexing `&set_import.cards[already_processed..cards_total]` with `.get(already_processed..cards_total).ok_or_else(...)` returning `IngestError::InvalidPlan`.
   - Switched `total_cards_processed += cards_total` and `cards.len() + 1` in `build_synthetic_lfs_audit` to saturating arithmetic.

2. **Whitespace-padded duplicate set code bypass (`src/checkpoint.rs`)**
   - `MultiSetIngestPlan::validate` inserted raw `checkpoint.set_code.clone()` into `seen_codes`, letting `"SET_A"` and `" SET_A "` pass as distinct entries. Normalized keys with `.trim().to_owned()`.
   - Switched `expected_completed += 1` to `saturating_add(1)`.

3. **Saturating counter hygiene (`src/manifest_entry_and_collector_bounds.rs`)**
   - Switched `rejected`, `skipped_duplicates`, and `accepted` increments in `ingest_manifest_entries_bounded` to `saturating_add(1)`. Both zero-escape `#[kani::proof]` harnesses remain untouched.

## Non-Blocking Observations

- All 4 `src/*.rs` files were already 100% pure ASCII with crate-root `#![forbid(unsafe_code)]`, zero gated tokens, and zero production `unsafe` code.
- `run_multi_set_ingest_showcase` uses `.expect(...)` solely on its static hardcoded 3-set fixture.

## Regression Tests

- Added `crates/ef-set-ingest-cli/tests/g140_set_ingest_cli_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - Oversized `cards_total` (`MAX_SET_COLLECTOR_TOTAL + 1` and `usize::MAX`) rejected fail-closed before allocation.
  - Whitespace-padded duplicate set codes (`"SET_A"` vs `" SET_A "`) rejected as `IngestError::DuplicateSetCode`.
  - Deterministic `report_hash` and `plan_hash` across repeated runs.

## Verification

- `cargo fmt -p ef-set-ingest-cli -- --check`: PASS
- `cargo clippy -j 2 -p ef-set-ingest-cli --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 5.49s)
- `cargo test -j 2 -p ef-set-ingest-cli --lib --tests --offline --locked`: PASS (24/24: 16 lib, 3 audit, 3 qa, 2 manifest_entry_and_collector_bounds_tests)
- `python3 scripts/check_wall.py`: PASS (3460 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=5 src_checked=4 escapes=0`)
