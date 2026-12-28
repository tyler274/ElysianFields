# Layer Dependency Solver Bounds

Pure-integer CR 613 object-layer index bounds (`1..=7`), strict monotonic
timestamp progression with deterministic tie-breaking, and bounded dependency
cycle-detection step caps for `ef-layer-dependency-solver`.

## Invariants

- **CR 613 layer bounds**: `clamp_cr613_layer_index_pure` and
  `validate_cr613_layer_index_pure` restrict object layer indices strictly to
  `1..=7`; `cr613_layer_index_of` maps `Layer1a..=Layer7e` into `1..=7` and
  returns `None` for `Layer10Player` and `Layer11Rule`.
- **Monotonic timestamps & tie-breaking**: `advance_monotonic_timestamp_pure`
  requires `next > prev`, `next_timestamp_checked_pure` fails closed on
  `u64::MAX`, and `compare_timestamp_tiebreak_pure` orders strictly by
  `(timestamp, effect_id)` ascending.
- **Bounded cycle-detection steps**: `clamp_cycle_step_cap_pure` clamps step
  caps into `[1, 4096]` (default `256`), and `step_cycle_detector_pure` fails
  closed with `CycleStepCapExhausted` once `steps_taken >= cap`.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`LAYER_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_cr613_layer_index_and_cycle_step_bounds`
- `kani_timestamp_monotonic_and_tiebreak_antisymmetric`
