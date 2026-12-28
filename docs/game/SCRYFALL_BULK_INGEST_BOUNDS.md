# Scryfall Bulk Ingest Bounds

Pure-integer batch chunk-size ceiling clamping, overflow-safe ingestion cursor
slicing (`offset + len <= total`), and exact
`accepted + skipped + rejected == total` conservation for
`ef-scryfall-bulk-ingest`.

## Invariants

- **Chunk-size clamping**: `clamp_scryfall_chunk_size_pure` clamps requested
  sizes into `[MIN_SCRYFALL_CHUNK_SIZE (1), MAX_SCRYFALL_CHUNK_SIZE (4_096)]`
  (default `256`).
- **Overflow-safe cursor slicing**: `slice_scryfall_cursor_clamped_pure`
  guarantees `offset <= total`, `len <= eff_cap`, and `offset + len <= total`;
  `slice_scryfall_cursor_checked_pure` fails closed on `usize` overflow or
  out-of-range bounds (`CursorOutOfBounds`).
- **Exact record conservation**: `ScryfallIngestAccounting` validates
  `accepted + skipped + rejected == total` via `u128` arithmetic, and
  `validate_ingest_stats_conservation` reconciles crate `IngestStats`.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`SCRYFALL_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_scryfall_chunk_and_cursor_overflow_safe`
- `kani_scryfall_ingest_accounting_exact_conservation`
