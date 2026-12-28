# G142.25 Scenario DSL Loop Guard and Full-Corpus Parity QA Report

Scope: targeted regression QA audit across `crates/ef-mtg-scenario-dsl` and `crates/ef-commander-full-corpus`, with zero `Cargo.toml` / `Cargo.lock` edits and zero production code changes required (no defects uncovered in the audited code paths).

## New Regression Test Suites

- `crates/ef-mtg-scenario-dsl/tests/g142_scenario_loop_guard_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
  - `loop_detector_eviction_boundary_and_engine_fingerprint_sensitivity` -- verifies `LoopStateFingerprint::from_engine` sensitivity to zone membership, phase transitions, and `trigger_signature`; verifies sliding-window `LoopDetector::new(2)` detects cycle length 2 (`CR 104.4b`) and cleanly evicts older entries beyond window capacity; verifies `serde_json` round-trip for all three `LoopDetectionOutcome` variants (`NoLoop`, `MandatoryInfiniteDraw`, `InterruptibleLoopAlert`).
  - `assert_loop_draw_enforces_exact_cycle_len_and_rejects_interruptible_loops` -- verifies `AssertLoopDraw { expected_cycle_len: Some(1) }` and wildcard `None` pass on mandatory cycles, mismatched `Some(3)` fails closed with `"mandatory loop draw detection"`, and interruptible cycles do not satisfy `AssertLoopDraw`.
  - `scenario_builder_handles_empty_players_elimination_and_zone_conservation` -- verifies empty player list fails closed with a `TurnOrder` error, `EliminatePlayer` (CR 800.4a) removes owned permanents cleanly followed by `PassAllPriority`, `find_object_zone` tracks registered objects, and `verify_zone_conservation` detects intra-zone duplicate `ObjectId`s.
  - `tournament_suite_ids_are_unique_categories_sum_exact_and_digests_repeat` -- verifies all 40 tournament scenarios (`TS-01`..`TS-40`) pass with unique IDs, exact `by_category` sum equality, and repeatable `suite_hash`.

- `crates/ef-commander-full-corpus/tests/g142_full_corpus_parity_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests):
  - `ratchet_parser_rejects_malformed_json_and_invalid_thresholds` -- verifies `parse_commander_ratchet_json` rejects malformed JSON (`FullCorpusError::Json`) plus invalid schema/threshold variants (`schema_version == 0`, `total_unique_cards_covered == 0`, `pods_generated == 0`, `layouts_covered != 23`, `families_covered != 12`, `min_unique_coverage_bps > 10_000`, `min_pairwise_coverage_bps > 10_000`).
  - `enforce_commander_ratchet_catches_every_single_metric_regression` -- verifies `enforce_commander_ratchet` succeeds at committed thresholds and rejects regressions in each of the 8 monotonic metrics (`total_unique_cards_covered`, `pods_generated`, `pairwise_pairs_covered`, `layouts_covered`, `families_covered`, `unique_coverage_bps`, `pairwise_coverage_bps`, `uncovered_outliers`).
  - `pairwise_t2_cases_have_valid_seat_permutations_and_zero_pod_clamping` -- verifies `generate_pairwise_t2_cases(0)` safely clamps pod assignment to index `0`, `generate_pairwise_t2_cases(7)` assigns `idx % 7`, every row carries a valid `{0, 1, 2, 3}` seat permutation and 16-char lowercase hex seed, and `verify_pairwise_t2_coverage` confirms `364/364` (`10_000` bps) completeness.
  - `parity_report_and_full_corpus_showcase_are_deterministic_and_pass_ratchet` -- verifies byte-identical `run_commander_parity_report_json()` across repeated runs, passing `smart_autopass`, `subgames_depth_1_to_4`, `layer_cycles`, `commander_tax`, and `archetypes` (`>= 25`), plus deterministic 28,000-card showcase digests with zero singleton/color-identity/deck-size/pod-seat violations and zero uncovered outliers.

## Audit Findings

- No blocking defects found in `ef-mtg-scenario-dsl` or `ef-commander-full-corpus`.
- `LoopDetector` clamps `max_window` to `2..=4_096` both at construction and during `observe`, keeping deserialized tampered states bounded.
- `run_commander_parity_report_json()` excludes wall-clock timing fields and yields byte-identical output across repeated executions.

## Verification Results

- `cargo fmt -p ef-mtg-scenario-dsl -p ef-commander-full-corpus -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-scenario-dsl -p ef-commander-full-corpus --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-mtg-scenario-dsl -p ef-commander-full-corpus --lib --tests`:
  - `ef-commander-full-corpus`: **52 passed, 0 failed, 0 ignored** (`lib`: 0, `commander_corner_case_parity_tests`: 4, `commander_full_corpus_tests`: 20, `commander_parity_tests`: 5, `corpus_index_and_batch_bounds_tests`: 2, `g140_commander_full_corpus_audit_tests`: 2, `g140_commander_full_corpus_qa_tests`: 3, `g141_complex_board_qa_tests`: 5, `g142_full_corpus_parity_qa`: 4, `g94_token_swarm_bot_stress_tests`: 3, `g97_perf_benchmark_tests`: 4)
  - `ef-mtg-scenario-dsl`: **22 passed, 0 failed, 0 ignored** (`lib`: 0, `g140_mtg_scenario_dsl_audit_tests`: 4, `g140_mtg_scenario_dsl_qa_tests`: 3, `g141_scenario_dsl_qa`: 4, `g142_scenario_loop_guard_qa`: 4, `scenario_dsl`: 5, `scenario_step_and_assertion_bounds_tests`: 2)
  - Combined total: **74 passed, 0 failed, 0 ignored**
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3658 file(s) scanned, 0 violations.`
