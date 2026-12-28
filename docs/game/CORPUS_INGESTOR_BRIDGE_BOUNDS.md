# Corpus Ingestor Bridge Bounds

Offline ingest batch size clamping, strict monotonic record-offset
verification, exact accepted + skipped + rejected accounting, and lowercase
SHA-256 byte-digest format guarding for `ef-corpus-ingestor-bridge`.

## Invariants

- **Batch size clamp**: `clamp_ingest_batch_size_pure` clamps requested batch
  sizes into `[MIN_INGEST_BATCH_SIZE (1), MAX_INGEST_BATCH_SIZE (4096)]`.
- **Monotonic offsets**: `validate_monotonic_record_offset_pure` accepts the
  first offset unconditionally and requires `candidate > prev` thereafter.
  Rejected records leave the watermark offset unchanged.
- **Digest format guard**: `validate_digest_bytes_format_pure` checks exact
  64-byte lowercase hexadecimal SHA-256 format with zero allocation, and
  `validate_record_digest` reuses `bundle::validate_sha256_hex`.
- **Exact accounting**: `IngestBatchVerifier` and `try_step_ingest_batch_pure`
  conserve `accepted + skipped + rejected == submitted` with
  `accepted <= max_batch_size`, failing closed on `u32::MAX` overflow with
  `IngestBoundsError::CounterOverflow`.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`INGESTOR_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_ingest_batch_size_and_monotonic_offset`
- `kani_ingest_accounting_conservation_and_cap_safe`
