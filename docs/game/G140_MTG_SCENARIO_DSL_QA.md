# G140 MTG Scenario DSL QA

Scope: `crates/ef-mtg-scenario-dsl` integration test `tests/g140_mtg_scenario_dsl_qa_tests.rs` (zero `src/`, `Cargo.toml`, or `Cargo.lock` edits).

## Verified Invariants

1. **Step Caps & Assertion Conservation Bounds**:
   - `clamp_scenario_step_cap_pure` clamps `0..=u32::MAX` into `MIN_SCENARIO_STEPS..=MAX_SCENARIO_STEPS` (`1..=4_096`), and `DEFAULT_SCENARIO_STEP_CAP == DEFAULT_LOOP_WINDOW`.
   - `validate_monotonic_step_index_pure` enforces strict advancement (`candidate > prev`) and fails closed with `StepCapExhausted` or `NonMonotonicStepIndex`.
   - `AssertionLedger::is_conserved` widens to `u64` so `(u32::MAX, 1, u32::MAX)` is rejected with `AssertionCountMismatch`; `record_checked` fails closed with `CounterOverflow` on both `Passed` and `Failed` at `u32::MAX`.
2. **Loop Detector & Wire Validation**:
   - `LoopDetector::new(0)` and `LoopDetector::new(1)` clamp minimum history window to `2`; `LoopDetector::default()` uses `DEFAULT_LOOP_WINDOW`.
   - `LoopDetectionOutcome` round-trips cleanly via JSON and rejects tampered `MandatoryInfiniteDraw` `rule_ref` strings.
   - `LoopStateFingerprint::from_engine` is deterministic and sensitive to `trigger_signature`; `verify_zone_conservation` passes on a fresh engine.
3. **Custom Scenario Execution & Deterministic Suite Digest**:
   - `ScenarioBuilder` executes both passing and failing custom scenarios without panicking, recording exact `assertions_checked` (including the built-in zone-conservation check, so 1 explicit assertion yields `2`), structured `failures`, and distinct deterministic `digest` values.
   - `run_all_tournament_scenarios(None)` runs all 40 scenarios deterministically (`suite_hash` identical across runs) and serializes cleanly with zero host/temp paths.
