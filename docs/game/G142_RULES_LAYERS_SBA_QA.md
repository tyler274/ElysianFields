# G142.19 Rules, CR 613 Layers, Replacement, SBA, and Commander QA Report

Scope: targeted regression QA audit across `crates/ef-mtg-oracle` and `crates/ef-mtg-mechanics` (plus their shared `ef-mtg-rules` dependency surface), with zero `Cargo.toml` / `Cargo.lock` modifications and zero production code changes required (no real bugs uncovered in the audited code paths).

## New Regression Test Suites

- `crates/ef-mtg-oracle/tests/g142_oracle_layers_loop_qa.rs` (`#![forbid(unsafe_code)]`, 6 tests):
  - `oracle_compiler_classifies_all_seven_cr613_layers_and_replacements` -- verifies `compile_oracle_text` maps representative rules text into all 7 CR 613 layers (`1..=7`, including Layer 6-before-7 Humility priority) and `OracleIr::ReplacementSpec`.
  - `cr613_full_seven_layer_pipeline_is_ordered_and_permutation_invariant` -- applies effects across Layers 1, 2, 3, 4, 5, 6, 7a, 7b, 7c, stat counters, and 7d simultaneously; asserts forward and reversed input orders yield identical `EffectiveCharacteristics` and exact `applied_effect_ids`.
  - `cr613_timestamp_ties_break_by_effect_id_and_switch_applies_counters_once` -- verifies same-layer, same-timestamp ties break deterministically by effect `id`, and double `SwitchPt` cancels while adding `+1/+1` counters exactly once.
  - `cr613_saturating_math_prevents_overflow_on_extreme_deltas_and_counters` -- verifies `i32::MAX` / `i32::MIN` deltas and `u32::MAX` counters saturate without overflow or panic.
  - `replacement_single_use_shields_command_zone_redirects_and_step_cap_guard` -- verifies zero-damage passthrough, `ShieldPreventAllOnce` `Active -> Consumed` transition, caller-side CR 614.5 applied-set + 64-step cap termination for non-consuming `PreventDamage`, repeatable CR 903.9a graveyard/exile redirection, and CR 903.9b hand opt-in/opt-out redirection.
  - `deterministic_oracle_and_layer_replay_json_matches_byte_for_byte` -- asserts repeated `compile_oracle_text` + `evaluate_layers` runs emit byte-for-byte identical canonical JSON.

- `crates/ef-mtg-mechanics/tests/g142_mechanics_sba_commander_qa.rs` (`#![forbid(unsafe_code)]`, 6 tests):
  - `player_loss_sbas_cover_life_library_poison_and_commander_damage_thresholds` -- covers CR 704.5a (0 life), CR 704.5b (empty library draw), CR 704.5c (9 vs 10 poison), CR 903.10a (10+11 across two commanders not lethal; 21 from one commander lethal; Standard format ignores 21+ commander damage), and non-short-circuiting `check_all_player_loss_sbas`.
  - `creature_sbas_and_token_cease_to_exist_handle_counters_and_bounds` -- covers CR 704.5f (0 toughness), CR 704.5g (lethal damage), non-creature immunity, `u32::MAX` counter / `i32::MIN` toughness saturation, and CR 704.5d token cease-to-exist cleanup.
  - `legend_rule_sbas_enforce_authoritative_controller_and_fail_closed_choices` -- covers `GameState::check_legend_rule_sbas` controller override from `permanents`, off-battlefield filtering, non-mutating rejection of invalid keep choice, plus `ef-mtg-mechanics` 3-way conflict audit, missing-choice rejection, and duplicate object ID rejection.
  - `commander_tax_saturation_and_cr903_9_zone_change_replacement` -- covers `CommanderTracker` tax escalation (`0 -> 2 -> 4`), partner independence, `u32::MAX` cast saturation, end-to-end `GameEngine` cast -> lethal SBA -> CR 903.9a command-zone redirect -> `CommanderTaxRequired { tax: 2 }` enforcement, and CR 903.9b library redirect opt-in.
  - `extended_mechanics_sbas_and_overflow_guards_behave_safely` -- covers Planeswalker `LoyaltyOverflow` and CR 704.5i zero-loyalty SBA, Saga `u32::MAX` saturation and CR 704.5s stack-held sacrifice suppression, Battle `u32::MAX` damage and CR 704.5v defeat SBA, and Aura/Equipment detachment SBAs (CR 704.5m/n/p).
  - `deterministic_game_state_snapshot_and_mechanics_parity_replay_match` -- asserts byte-for-byte identical `GameState::to_snapshot_json()` round-trip snapshots and deterministic `run_mechanics_parity_suite()` reports across repeated executions.

## Audit Findings & Scope Boundaries

- **No production defects found** in the audited `ef-mtg-oracle`, `ef-mtg-mechanics`, and `ef-mtg-rules` layer/replacement/SBA/commander paths.
- **Cross-crate architectural boundary (verified, not duplicated)**:
  - Mandatory infinite-loop game-draw detection (CR 104.4b) resides in sibling crate `crates/ef-mtg-scenario-dsl/src/loop_guard.rs`, outside the dependency graph of `ef-mtg-oracle` and `ef-mtg-mechanics`.
  - Bounded multi-step replacement DAG evaluation (CR 614.5, `DEFAULT_MAX_REPLACEMENT_STEPS = 64`) resides in sibling crate `crates/ef-mtg-subgames/src/replacement_dag.rs`.
  - Within `ef-mtg-rules::triggers::apply_replacement`, `PreventDamage` is a single-pass helper that intentionally leaves `ReplacementState::Active` unconsumed; callers chaining multiple events must track applied effect IDs and step caps (verified in `g142_oracle_layers_loop_qa`).
  - `PermanentState::stat_counter_delta` clamps `+1/+1` and `-1/-1` counter counts individually via `i32::try_from(...).unwrap_or(i32::MAX)` before subtracting, preventing panics/wrapping on `u32::MAX` counts (noted as an expected saturating boundary at `> i32::MAX`).
  - `GameState::check_state_based_actions` and `GameEngine::destroy_creature_with_replacements` check stored `is_creature` / `CardKind::Creature` flags rather than re-evaluating Layer 4 animated types; noted for awareness when wiring Layer 4 creature animation into live SBA loops.

## Verification Results

- `cargo fmt -p ef-mtg-oracle -p ef-mtg-mechanics -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mtg-oracle -p ef-mtg-mechanics --all-targets -- -D warnings`: PASS
- `cargo test -j 2 --offline --locked -p ef-mtg-oracle -p ef-mtg-mechanics --lib --tests`:
  - `ef-mtg-mechanics`: **36 passed, 0 failed, 0 ignored** (`lib`: 0, `g140_mtg_mechanics_audit_tests`: 3, `g140_mtg_mechanics_qa_tests`: 3, `g141_mechanics_edge_qa`: 3, `g142_mechanics_sba_commander_qa`: 6, `legend_saga_dfc_layer_guards_tests`: 4, `mechanics_parity`: 17)
  - `ef-mtg-oracle`: **30 passed, 0 failed, 0 ignored** (`lib`: 0, `g140_mtg_oracle_audit_tests`: 3, `g140_mtg_oracle_qa_tests`: 4, `g141_oracle_mechanics_qa`: 4, `g142_oracle_layers_loop_qa`: 6, `oracle_cost_and_trigger_parser_bounds_tests`: 2, `oracle_text_bounds_and_keywords_tests`: 2, `universal_oracle`: 9)
  - Combined total: **66 passed, 0 failed, 0 ignored**
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3648 file(s) scanned, 0 violations.`
