# G140.227: `ef-mtg-bulk` QA Verification

## Scope
Integration QA suite in `crates/ef-mtg-bulk/tests/g140_mtg_bulk_qa_tests.rs` exercising the public API of `ef-mtg-bulk` with zero source edits and zero new dependencies.

## Verified Invariants
- **Bulk Chunk Bounds, Overflow Safety, and Accounting Conservation**:
  - `clamp_bulk_chunk_size_pure` clamps values into `[MIN_BULK_CHUNK_SIZE, MAX_BULK_CHUNK_SIZE]` (`1..=4_096`).
  - `slice_bulk_catalog_chunk_pure` clamps offsets past `total` and saturates oversized requests cleanly within bounds.
  - `slice_chunk_checked_pure` rejects `offset + len > total` and `usize` overflow with `BulkBoundsError::ChunkOutOfBounds`.
  - `BulkChunkAccounting::step_checked` conserves `processed + skipped + rejected` and fails closed with `CounterOverflow` at `u32::MAX` for all three dispositions.
- **Deduplication and Tier Accounting Conservation**:
  - `archetype_100_atomic_json()` parses into exactly 100 unique card names via `parse_set_import`.
  - Duplicate keys in `AtomicCards` JSON coalesce cleanly to a single entry (last-write-wins via map deserialization).
  - Duplicate `RawImportCard` rows supplied directly in `NormalizedSetImport` remain conserved across `auto_complete + partial_assist + manual_swarm` and produce unique worklist `task_id` entries across lanes.
- **Campaign Digest Determinism, Sensitivity, and Fail-Closed Ratchet**:
  - `campaign_hash` and `worklist_hash` are identical across repeated runs and sensitive to `batch_size`, `lane_count`, and `cr_rules_enabled`.
  - `enforce_ratchet` fails closed with `BulkImporterError::RatchetViolation` on `NaN`, `+Inf`, and negative-ceiling ratchet baselines.
