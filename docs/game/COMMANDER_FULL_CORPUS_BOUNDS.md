# Commander Full-Corpus Index and Batch Bounds

Pure-integer, zero-Bevy module in
`crates/ef-commander-full-corpus/src/corpus_index_and_batch_bounds.rs`.

## Guarantees

1. **Bounded corpus pagination (`clamp_corpus_page_pure`)**:
   - Clamps batch ceiling to `1..=512` and enforces `offset + len <= total`
     with zero overflow across arbitrary `usize` inputs.
2. **Exact coverage basis points (`corpus_coverage_bps_pure`)**:
   - Reuses `BPS_SCALE` (`10_000`) from `crate::ratchet`.
   - Fails closed on `total == 0` (`ZeroTotal`) and `covered > total`
     (`CoveredExceedsTotal`), returning exact floored `0..=10_000` bps.
3. **Fail-closed duplicate rejection (`validate_unique_corpus_batch`)**:
   - Uses `BTreeSet` (zero unordered maps) to reject duplicates
     (`DuplicateEntryId`) and oversized batches (`BatchTooLarge`).
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_corpus_page_slice_never_overflows_or_exceeds_total`
   - `prove_corpus_coverage_bps_exact_and_bounded`
