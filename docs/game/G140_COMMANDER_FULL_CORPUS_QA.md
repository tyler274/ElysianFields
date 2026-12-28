# G140 4-Player Commander Full-Corpus Coverage & Permutation QA

Integration QA summary for `crates/ef-commander-full-corpus/tests/g140_commander_full_corpus_qa_tests.rs`.

## Verified Scenarios

1. **Corpus accounting bounds & fail-closed validation** (`corpus_accounting_bounds_and_fail_closed_validation`):
   - `effective_batch_limit_pure` clamps into `1..=MAX_CORPUS_BATCH_LEN`.
   - `clamp_corpus_page_pure` guarantees `offset + len <= total` even on `usize::MAX` inputs.
   - `corpus_coverage_bps_pure` fails closed on `total == 0` (`ZeroTotal`) and `covered > total` (`CoveredExceedsTotal`), and produces exact `0..=10_000` bps.
   - `validate_unique_corpus_batch` accepts empty batches (`Ok(0)`) and rejects duplicates (`DuplicateEntryId`) and oversized slices (`BatchTooLarge`).
2. **Pairwise `t=2` permutation determinism & completeness** (`pairwise_t2_permutations_are_deterministic_and_complete`):
   - Repeat calls to `generate_pairwise_t2_cases()` produce identical sequences covering all `TOTAL_EXPECTED_PAIRS` (`10_000` bps, zero missing pairs).
3. **Full 28k set-cover & card-family coverage invariants** (`commander_set_cover_and_family_coverage_invariants`):
   - Empty catalog input fails closed.
   - Repeated `build_commander_set_cover` runs produce identical reports with `28_000` unique cards covered (`10_000` bps), exact deck-slot accounting (`pods_generated * 4 * 100`), zero legality violations, and positive coverage across all `23` layout keys and all `12` mechanic families.
