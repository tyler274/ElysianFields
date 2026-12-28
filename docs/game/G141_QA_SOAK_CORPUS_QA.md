# G141.76 QA Soak and Extended Corpus QA Report

## Scope

Offline adversarial QA suites added without runtime, `Cargo.toml`, or `Cargo.lock` modifications:

- `crates/ef-qa-soak/tests/g141_qa_soak_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)
- `crates/ef-qa-corpus-extended/tests/g141_qa_corpus_ext_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests)

## Verified Invariants

### `ef-qa-soak` (12/12 tests passing)

- **Tick clamping, outcome conservation, and release gate**: `clamp_soak_ticks_pure` clamps into `1..=100_000` (`MIN_SOAK_TICKS..=MAX_SOAK_TICKS`); `validate_soak_ticks_pure` rejects `0` and `MAX_SOAK_TICKS + 1`; `pass_rate_bps_pure` handles zero runs (`0`), clamping above `100%` (`10_000`), and `u64::MAX`; `validate_soak_release_gate_pure` fails closed on zero runs, crashes (`CrashDetected`), failures (`FailuresDetected`), and overflowed or mismatched sums (`check_soak_outcome_conservation_pure`).
- **Deterministic Commander and Roguelike soak passes**: repeated `run_commander_soak` (`2` games x `6` turns) and `run_roguelike_soak` (`2` runs across `6` planes) produce identical reports and zero invariant violations while distinct seeds diverge `determinism_hash`.
- **Full soak suite and oversized config rejections**: `run_full_soak_suite` audits all `16` evergreen staple cards and `37` HSR catalog cards with `0` violations (including early-volume spoiler-term check); exceeding `MAX_COMMANDER_SOAK_GAMES` (`10_000`), `MAX_SOAK_TICKS` (`100_000`), or `MAX_ROGUELIKE_SOAK_RUNS` (`10_000`) fails closed immediately with `0` completed iterations.

### `ef-qa-corpus-extended` (26/26 tests passing)

- **Fail-closed release readiness scorecard**: `compute_release_readiness_scorecard` passes canonical `11`-axis reports (`100.0%`, `ready_for_playtest == true`) and rejects empty reports, mismatched `total_axes`, missing axes, duplicate axes, zero-check axes, forged `passed_axes` / `total_violations` mismatches, and false `all_passed` flags.
- **Complex board-state torture suite and pure invariants**: `check_token_wipe_conservation_pure` conserves surviving + destroyed tokens across exact/overkill/saturating inputs; `transfer_monarch_on_combat_damage` transfers only on positive unblocked damage to the crown holder; `validate_goaded_attack_pure` enforces goad targets and blocks self-attacks; `run_complex_board_state_qa_suite` passes `5/5` scenarios with exact LIFO ordering and `0` dangling token IDs.
- **Deterministic 11-axis extended soak**: `run_extended_qa_soak` produces identical reports and digests on repeated identical seeds, diverges across distinct seeds, executes non-zero checks with zero violations on every axis (`SoakAxisKind::ALL`), and passes `compute_release_readiness_scorecard`.

## Non-Blocking Observations

1. **Saturating addition in token wipe conservation (`ef-qa-corpus-extended`)**: `check_token_wipe_conservation_pure` uses `saturating_add` when summing `spawned_creatures + spawned_treasures`, so `(u64::MAX, 10)` saturates both sides and returns `conserved == true`.
2. **Local hash module (`ef-qa-soak`)**: `ef-qa-soak/src/lib.rs` maintains local `Fnv1a` and `mix_seed` helpers rather than reusing `ef_core::digest`.
3. **Percentage float field (`ef-qa-corpus-extended`)**: `ReleaseReadinessScorecard::overall_score_pct` stores an `f64` percentage for display while gating logic uses exact integer axis/violation counts.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-qa-soak -p ef-qa-corpus-extended -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-qa-soak -p ef-qa-corpus-extended --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-qa-soak -p ef-qa-corpus-extended --lib --tests`: PASS (`38/38`)
  - `ef-qa-soak` (`12/12`): lib `0`, `g140_qa_soak_audit_tests` `3`, `g140_qa_soak_qa_tests` `2`, `g141_qa_soak_qa` `3`, `soak_duration_and_conservation_bounds_tests` `2`, `soak_suite` `2`
  - `ef-qa-corpus-extended` (`26/26`): lib `0`, `complex_board_state_qa_tests` `2`, `extended_qa_soak` `16`, `g140_qa_corpus_extended_audit_tests` `2`, `g140_qa_corpus_extended_qa_tests` `3`, `g141_qa_corpus_ext_qa` `3`
- `python3 scripts/check_wall.py`: PASS (`3611 file(s) scanned, 0 violations`)
