# MTG Bulk Catalog Bounds

Pure-integer bulk catalog chunk slicing (`offset + len <= total`, overflow-safe),
chunk-size ceiling clamping, and exact `processed + skipped + rejected`
accounting for `ef-mtg-bulk`.

## Invariants

- **Chunk-size clamping**: `clamp_bulk_chunk_size_pure` clamps requested sizes
  into `[MIN_BULK_CHUNK_SIZE (1), MAX_BULK_CHUNK_SIZE (4_096)]` (default `256`).
- **Overflow-safe chunk slicing**: `slice_bulk_catalog_chunk_pure` clamps
  `offset <= total` and `len <= eff_cap` with `offset + len <= total`;
  `slice_chunk_checked_pure` fails closed on `usize` overflow or out-of-range
  bounds (`ChunkOutOfBounds`).
- **Exact accounting**: `BulkChunkAccounting::step_checked` conserves
  `processed + skipped + rejected == submitted` and fails closed on `u32::MAX`
  overflow (`CounterOverflow`).

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`BULK_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_bulk_chunk_slice_overflow_safe_and_bounded`
- `kani_bulk_chunk_accounting_exact_conservation`
