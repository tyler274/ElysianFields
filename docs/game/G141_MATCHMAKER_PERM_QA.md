# G141.53 Matchmaker & Permutation Matrix QA Report

Ticket: `DAB-2951` (`[G141.53]`)
Branch: `feat/g141-matchmaker-perm-qa` (off `e0fcf76f`)

## Scope

Inspected and added integration QA suites for:

- `crates/ef-commander-matchmaker` (`ante_visibility_and_pod_fairness.rs`, `leaderboard.rs`, `lib.rs`, `queue.rs`, `rule0_pod_matcher.rs`, `types.rs`)
- `crates/ef-commander-permutation-matrix` (`axes.rs`, `card_corpus_coverage_and_permutation_bounds.rs`, `generator.rs`, `lib.rs`, `ratchet.rs`, `report.rs`)

Zero edits were made to `Cargo.toml`, `Cargo.lock`, rules assets, or runtime source files.

## QA Suites Added

1. `crates/ef-commander-matchmaker/tests/g141_matchmaker_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
   - `bracket_elo_bounds_and_expected_score_symmetry`: `QueueEntry::new` empty/bracket (`0`, `6`) rejections vs `1..=5` acceptance; `MatchmakerConfig::validate` negative/inverted/over-10_000 rejections; `allowed_elo_spread(u32::MAX)` saturation; `expected_score_bps(d) + expected_score_bps(-d) == 10_000` across `0..=i32::MAX`; and zero-sum `total_elo_pool()` conservation across 1v1 and 4-player pod updates.
   - `queue_timeout_cancel_duplicate_and_tick_saturation`: duplicate enqueue, unknown/valid dequeue cancel, `advance_ticks(u32::MAX)` saturation without wrap, conflicting Rule-0 tags never matching, and deterministic JSON roundtrip + `digest_fnv1a64()`.
   - `segregated_pod_queue_visibility_ante_and_bracket5_discrepancy`: `age_wait_ticks_pure(u64::MAX, u64::MAX)` saturation, `MAX_SEGREGATED_QUEUE_CAPACITY` (`256`) enforcement, strict `NoAnte`/`AnteEnabled`, `Closed`/`CommandersOnly`/`Open`, and `override_digest` isolation (never mixing 3-player pools across keys), and regression check documenting the Bracket 5 rejection discrepancy below.
   - `rule0_pod_matcher_banlist_parity_and_determinism`: order/case-insensitive `compute_banlist_hash`, all 4 `Rule0IncompatibilityReason` rejections, deterministic `seat_swiss_4pods` isolation and `rule0_round_digest_hex`, and deterministic `showcase_commander_matchmaker()`.
2. `crates/ef-commander-permutation-matrix/tests/g141_permutation_matrix_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `coverage_bps_budget_and_shard_partition_conservation`: `coverage_bps_checked_pure` (`ZeroTotal`, `CoveredExceedsTotal`, `u64::MAX`), `assert_monotonic_coverage_pure` (`CoverageRegression`), `cartesian_product_saturating`, `clamp_permutation_budget_pure`, `compute_shard_range_pure` / `partition_shards` (`MAX_SHARD_COUNT + 1` rejection, contiguous disjoint sum equal to `total`), and deterministic `digest_coverage_and_shards`.
   - `t2_and_t3_coverage_completeness_and_case_validation`: complete `t=2` matrix (`66` unordered / `132` ordered pairs, 4 politics submodes, 4 seat rotations), `validate_pair_case` rejecting identical axes, curated `t=3` suite (`24` distinct triples covering all 12 axes and 4 politics submodes), and deterministic `digest_t2_matrix` / `digest_t3_triples`.
   - `ratchet_enforcement_and_showcase_determinism`: `load_committed_permutation_ratchet()` validation, malformed JSON rejection, fail-closed `enforce_permutation_ratchet` across regression vectors, and deterministic `run_commander_permutation_matrix_showcase()` (`all_passed == true`).

## Real Bug & Non-Blocking Observations

- **Resolved (`G141.57` / `DAB-2955`) in `crates/ef-commander-matchmaker/src/ante_visibility_and_pod_fairness.rs`**: `SegregatedPodQueue::enqueue` previously checked `RULE0_MAX_BRACKET` (`4`) instead of `types::MAX_BRACKET` (`5`), rejecting valid Bracket 5 tickets despite its doc comment, error message (`expected 1..=5`), and Kani proof specifying `1..=5`. Now validates against `types::MIN_BRACKET..=types::MAX_BRACKET` (`1..=5`), accepts and forms Bracket 5 pods, and rejects `0` and `6` fail-closed.
- Non-blocking: `MatchmakerQueue` in `crates/ef-commander-matchmaker/src/queue.rs` has no hard capacity cap, unlike `SegregatedPodQueue`'s `MAX_SEGREGATED_QUEUE_CAPACITY = 256`.
- Non-blocking DRY note: `crates/ef-commander-permutation-matrix/src/axes.rs` defines a local `fnv1a_64` helper (since `ef-core` is not a direct dependency).

## Verification

All offline gates passed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-matchmaker -p ef-commander-permutation-matrix -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-matchmaker -p ef-commander-permutation-matrix --all-targets -- -D warnings`: PASS (0 warnings, 10.91s)
- `cargo test -j 2 --offline --locked -p ef-commander-matchmaker -p ef-commander-permutation-matrix --lib --tests`: PASS (`80/80`: `ef-commander-matchmaker` `46/46` [0, 2, 2, 2, 3, 4, 30, 3]; `ef-commander-permutation-matrix` `34/34` [0, 2, 4, 3, 3, 22])
- `python3 scripts/check_wall.py`: PASS (`3569 file(s) scanned, 0 violations`)
