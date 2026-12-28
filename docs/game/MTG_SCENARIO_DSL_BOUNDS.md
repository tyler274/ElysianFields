# MTG Scenario DSL Bounds

Pure-integer scenario step-count clamping (`1..=cap`), exact assertion
conservation (`passed + failed == executed`), and strict monotonic step-index
validation for `ef-mtg-scenario-dsl`.

## Invariants

- **Step cap clamping**: `clamp_scenario_step_cap_pure` clamps requested step
  ceilings into `[MIN_SCENARIO_STEPS (1), MAX_SCENARIO_STEPS (4_096)]`, with
  `DEFAULT_SCENARIO_STEP_CAP` aligned to `DEFAULT_LOOP_WINDOW`.
- **Monotonic step indexing**: `validate_monotonic_step_index_pure` enforces
  `0 <= candidate < eff_cap` and `candidate > prev`.
- **Assertion conservation**: `AssertionLedger::record_checked` preserves
  `passed + failed == executed`, failing closed on unconserved starting states
  (`AssertionCountMismatch`) or `u32::MAX` overflow (`CounterOverflow`).

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`SCENARIO_DSL_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_scenario_step_cap_and_monotonic_index`
- `kani_assertion_ledger_exact_conservation`
