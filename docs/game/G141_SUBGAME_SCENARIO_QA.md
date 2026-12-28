# G141.71 Recursive Subgame Engine and Scenario DSL QA Report

## Scope

Offline adversarial QA suites added without runtime, `Cargo.toml`, or `Cargo.lock` modifications:

- `crates/ef-recursive-subgame-engine/tests/g141_recursive_subgame_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests)
- `crates/ef-mtg-scenario-dsl/tests/g141_scenario_dsl_qa.rs` (`#![forbid(unsafe_code)]`, 4 tests)

## Verified Invariants

### `ef-recursive-subgame-engine` (36/36 tests passing)

- **Depth clamping, push/pop symmetry, and card-partition conservation**: `clamp_subgame_depth_cap_pure` clamps `0..=MAX_SUBGAME_DEPTH` (`0..=4`) including `usize::MAX`; `clamp_subgame_depth_pure` enforces effective cap; `SubgameDepthState::push_subgame_pure` / `pop_subgame_pure` reject depth `5` (`MaxDepthReached`) and root pop (`EmptySubgameStack`); `partition_cards_pure`, `validate_card_partition_conservation_pure`, and `restore_parent_cards_pure` preserve exact `subgame_cards + remaining_cards == total_cards` and reject `u32::MAX + 1` overflow.
- **CR 727 engine configuration, depth cap, and sideboard wish boundaries**: `new_root` rejects `< 2` players, duplicate player IDs, and non-positive starting life; `resolve_current_subgame` / `pop_stack_frame` fail closed at root depth `0`; `enter_subgame` rejects `max_depth > MAX_SUBGAME_DEPTH`, negative `FixedLifeLoss`, and depth `5` pushes (`DepthCapExceeded`); `check_wish_boundary` enforces `InSuspendedParentGame`, `AlreadyInActiveSubgame`, `NotOwnedByRequester`, and `NotInSideboardPool`, releasing scoped wish claims and preserving parent tax/damage/stack digests across full `4 -> 0` unwind.
- **Tampered parent restoration checksum fail-closed guard**: mutating `suspended_parents[0].parent_digest_before` inside serialized snapshot JSON triggers `SubgameEngineError::ParentDigestMismatch` on unwind while re-pushing the suspended frame (depth remains `1`); mismatched `active.depth` vs `suspended_parents.len()` is rejected during `from_snapshot_json`.
- **CR 727.4 life-halving math and showcase determinism**: `compute_life_loss` / `apply_life_penalty` verify `40 -> 20`, `21 -> 10`, `1 -> 0`, `0 -> 0`, negative life, `i32::MAX` (`1_073_741_824` loss without overflow), `None`, and `FixedLifeLoss`; `run_recursive_subgame_showcase` and `run_recursive_subgame_showcase_json` are deterministic and pure ASCII.

### `ef-mtg-scenario-dsl` (18/18 tests passing)

- **Step-cap clamping, monotonic indices, and assertion ledger conservation**: `clamp_scenario_step_cap_pure` clamps into `1..=4_096`; `validate_monotonic_step_index_pure` enforces strict advancement and rejects `>= cap`; `AssertionLedger::record_checked` conserves `passed + failed == executed`, rejects corrupt starting ledgers (`AssertionCountMismatch`), and rejects `u32::MAX` increments (`CounterOverflow`).
- **Loop detector window bounds, cycle classification, and serde guards**: `LoopDetector::new` clamps `max_window` to `2..=MAX_LOOP_WINDOW` (`4_096`); mandatory 3-step cycle returns `MandatoryInfiniteDraw { cycle_len: 3, rule_ref: "CR 104.4b" }`; interruptible cycle returns `InterruptibleLoopAlert`; `reset()` clears history; deserializing a forged `rule_ref` string fails closed.
- **DSL caps, illegal actions, and malformed JSON**: scripts exceeding `MAX_SCENARIO_STEPS` (`4_096`) and `AdvancePhase { steps > MAX_SCENARIO_STEPS }` fail closed as recorded failures; illegal `GameAction::PassPriority` from a non-holder records failure without panicking; malformed JSON and unknown `ScenarioStep` variants fail closed in `serde_json`.
- **Single-zone `ObjectId` conservation and deterministic 40-scenario suite**: `verify_zone_conservation` passes clean boards and flags cross-zone duplicates; `run_all_tournament_scenarios(None)` executes all `40/40` scenarios deterministically with identical `suite_hash` across runs, and category filters partition `40` exactly across all `6` `ScenarioCategory::ALL` groups.

## Non-Blocking Observations

1. **Structured builder vs text grammar (`ef-mtg-scenario-dsl`)**: scenarios are authored through the serde-serializable `ScenarioBuilder` / `ScenarioStep` AST rather than a free-form text parser; malformed syntax, unknown variants, and forged `rule_ref` values are gated at `serde_json` deserialization time.
2. **Local hash module (`ef-recursive-subgame-engine`)**: `ef-recursive-subgame-engine/src/hash.rs` maintains local `Fnv1a64` and `SplitMix64` helpers, whereas `ef-mtg-scenario-dsl` re-exports `ef_core::digest::fnv1a_64_update`.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-recursive-subgame-engine -p ef-mtg-scenario-dsl -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-recursive-subgame-engine -p ef-mtg-scenario-dsl --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-recursive-subgame-engine -p ef-mtg-scenario-dsl --lib --tests`: PASS (`54/54`)
  - `ef-recursive-subgame-engine` (`36/36`): lib `0`, `g140_recursive_subgame_engine_audit_tests` `3`, `g140_recursive_subgame_engine_qa_tests` `4`, `g141_recursive_subgame_qa` `4`, `recursive_subgame_tests` `23`, `subgame_depth_and_stack_bounds_tests` `2`
  - `ef-mtg-scenario-dsl` (`18/18`): lib `0`, `g140_mtg_scenario_dsl_audit_tests` `4`, `g140_mtg_scenario_dsl_qa_tests` `3`, `g141_scenario_dsl_qa` `4`, `scenario_dsl` `5`, `scenario_step_and_assertion_bounds_tests` `2`
- `python3 scripts/check_wall.py`: PASS (`3601 file(s) scanned, 0 violations`)
