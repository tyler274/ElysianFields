# G143.33 QA Report: Commander Matchmaker, Permutation Matrix, and Smart Bots

## Scope

Verified three pure-Rust crates on branch `feat/g143-matchmaker-perms-bots-qa` (off `ef896fd9`):

1. `crates/ef-commander-matchmaker`
2. `crates/ef-commander-permutation-matrix`
3. `crates/ef-commander-smart-bots`

Zero production defects required modification across these three crates. Three targeted G143 integration test suites (`#![forbid(unsafe_code)]`) were added to exercise queue segregation/fairness bounds, permutation coverage & ratchet regression rejection, smart-bot threat/truce overrides, checked hypergeometric draw-odds conservation, and pure-ASCII deterministic showcases.

## Added Test Suites

- `crates/ef-commander-matchmaker/tests/g143_matchmaker_fairness_qa.rs` (3 tests)
  - `g143_segregation_isolates_ante_visibility_and_override_digests`: strict separation of `PodAnteMode`, `PodVisibilityPolicy`, and `override_digest`, saturating wait-tick aging, exact bracket spread, and 16-hex-char pod digest.
  - `g143_queue_validation_duplicates_bracket_bounds_and_capacity`: bracket `1..=5` rejection (`0`, `6`) and `MAX_SEGREGATED_QUEUE_CAPACITY` fail-closed enforcement.
  - `g143_matchmaker_showcase_deterministic_and_ascii`: deterministic showcase struct and pure-ASCII JSON.
- `crates/ef-commander-permutation-matrix/tests/g143_permutation_coverage_qa.rs` (2 tests)
  - `g143_coverage_bps_budget_and_disjoint_shard_partition`: checked coverage basis-point errors (`ZeroTotal`, `CoveredExceedsTotal`, `CoverageRegression`), saturating Cartesian product, `MAX_PERMUTATION_BUDGET` clamping, contiguous disjoint shard partitioning summing to `total`, and deterministic digest.
  - `g143_committed_ratchet_and_showcase_determinism`: `load_committed_permutation_ratchet()` + `enforce_permutation_ratchet()` passing on current metrics and rejecting a 1-bps regression; deterministic `report_digest_hex` and pure-ASCII JSON.
- `crates/ef-commander-smart-bots/tests/g143_smart_bots_qa.rs` (3 tests)
  - `g143_threat_component_caps_truce_override_and_ranking`: component bps caps under extreme inputs, urgent commander-lethal overriding truce discount, eliminated seat zeroing, invalid viewer seat rejection, and deterministic 4-player pod ranking.
  - `g143_draw_odds_checked_bounds_and_conservation`: fail-closed validation on zero population, `successes > population`, draw window overflow, unsupported `min_hits`, `at_least_k_bps + miss_bps == MAX_BPS` conservation, and clamped pigeonhole/zero-hit edge cases.
  - `g143_smart_bots_showcase_deterministic_and_ascii`: 5 HSR personalities, deterministic 4-bot match report, and pure-ASCII JSON.

## Verified Offline Gate Results

All checks executed offline inside `nix develop` with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-commander-matchmaker -p ef-commander-permutation-matrix -p ef-commander-smart-bots -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-matchmaker -p ef-commander-permutation-matrix -p ef-commander-smart-bots --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-commander-matchmaker -p ef-commander-permutation-matrix -p ef-commander-smart-bots --lib --tests`: **152 passed, 0 failed**
  - `ef-commander-matchmaker`: **53 passed, 0 failed** (lib 0, `ante_visibility_and_pod_fairness_tests` 2, `ascii_hud_snapshot_tests` 2, `g140_commander_matchmaker_audit_tests` 2, `g140_commander_matchmaker_qa_tests` 3, `g141_matchmaker_qa` 4, `g142_matchmaker_bracket_qa` 4, `g143_matchmaker_fairness_qa` 3, `matchmaker_tests` 30, `rule0_pod_matcher_tests` 3)
  - `ef-commander-permutation-matrix`: **36 passed, 0 failed** (lib 0, `card_corpus_coverage_and_permutation_bounds_tests` 2, `g140_commander_permutation_matrix_audit_tests` 4, `g140_commander_permutation_matrix_qa_tests` 3, `g141_permutation_matrix_qa` 3, `g143_permutation_coverage_qa` 2, `permutation_matrix` 22)
  - `ef-commander-smart-bots`: **63 passed, 0 failed** (lib 0, `g140_commander_smart_bots_audit_tests` 3, `g140_commander_smart_bots_qa_tests` 4, `g141_smart_bots_qa` 4, `g143_smart_bots_qa` 3, `g94_swarm_bot_stress_tests` 5, `privacy_odds_and_persona_policy_tests` 3, `probability_policy_tests` 6, `qa_bot_tutorial_perf_gate` 3, `smart_bots_tests` 29, `threat_eval_and_draw_odds_bounds_tests` 3)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3775 file(s) scanned, 0 violations.`

## Audit Notes

- All three crates preserve `#![forbid(unsafe_code)]`, pure-integer deterministic math, and fail-closed boundary validation.
- Matchmaking strictly isolates `NoAnte`/`AnteEnabled`, visibility policies, and ruleset override digests across pods.
