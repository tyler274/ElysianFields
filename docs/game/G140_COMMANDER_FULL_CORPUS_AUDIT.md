# G140.406 Audit: `ef-commander-full-corpus`

- Scope: `crates/ef-commander-full-corpus/src/` (branch `feat/g140-commander-full-corpus-audit` off `a8a565d8`)
- Dependencies / rules: zero `Cargo.toml` / `Cargo.lock` / rules edits; zero new duplicate hash helpers.

## Findings and Fixes

1. **Catalog materialization & set-cover OOM/overflow caps (`crates/ef-commander-full-corpus/src/{set_cover,lib}.rs`)**
   - Added and re-exported `MAX_SET_COVER_CARD_COUNT = 200_000`.
   - Clamped `target_card_count` and `chunk_size` in `build_catalog_entries_from_scale` before `Vec::with_capacity` to prevent OOM abort on unbounded inputs.
   - Rejected `entries.len() > MAX_SET_COVER_CARD_COUNT` in `build_commander_set_cover` with `FullCorpusError::InvalidPodConfig`.
   - Switched `total_deck_slots_assigned`, `overlap_deck_slots`, `new_maindeck_cards`, `overlap_maindeck_cards`, and `digest_buf` capacity calculations to saturating arithmetic.
2. **Subgame life-halving & divergence overflow guards (`crates/ef-commander-full-corpus/src/commander_parity.rs`)**
   - Switched `(life_seat1 + 1) / 2`, `life_seat1 -= loss`, `(expected_life + 1) / 2`, and `expected_life -= ...` in `run_cr727_depth_1_to_4_parity` to `saturating_add` / `saturating_sub`.
   - Switched `total_divergences` sum in `run_28_archetype_differential_suite` to `saturating_add`.
3. **Verified clean invariants**
   - Crate-root `#![forbid(unsafe_code)]` present in `src/lib.rs`.
   - All 8 `src/*.rs` files are 100% pure ASCII with zero `.unwrap()`, `.expect()`, `unsafe`, or restricted path/token leaks.
   - Zero-escape `#[cfg(kani)]` harnesses in `src/corpus_index_and_batch_bounds.rs` (2) remain intact.

## Tests Added

- `crates/ef-commander-full-corpus/tests/g140_commander_full_corpus_audit_tests.rs` (2 tests):
  - `set_cover_caps_catalog_materialization_and_rejects_oversized_or_zero_chunk`
  - `ratio_bps_and_ratchet_guard_zero_denominator_and_overflow`

## Offline Verification Gates

Executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p ef-commander-full-corpus -- --check`: PASS
- `cargo clippy -j 2 -p ef-commander-full-corpus --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 0.53s)
- `cargo test -j 2 -p ef-commander-full-corpus --lib --test g140_commander_full_corpus_audit_tests --test g140_commander_full_corpus_qa_tests --test corpus_index_and_batch_bounds_tests --test commander_parity_tests --offline --locked`: PASS (12/12: lib 0/0 [0.00s], `commander_parity_tests` 5/5 [0.01s], `corpus_index_and_batch_bounds_tests` 2/2 [0.00s], `g140_commander_full_corpus_audit_tests` 2/2 [0.01s], `g140_commander_full_corpus_qa_tests` 3/3 [0.20s]; build 34.13s)
- `python3 scripts/check_wall.py`: PASS (`3350 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
