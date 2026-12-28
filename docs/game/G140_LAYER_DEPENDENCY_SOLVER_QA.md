# G140 Layer Dependency Solver QA

Integration QA suite `crates/ef-layer-dependency-solver/tests/g140_layer_dependency_solver_qa_tests.rs`
validates three contracts strictly through the public API of `ef-layer-dependency-solver`
(`#![forbid(unsafe_code)]`, pure ASCII):

1. **CR 613 layer ordering and monotonic timestamp bounds**:
   Verifies `Layer::all_ordered()` covers all 14 layers in exact CR 613 order, object-layer
   index mapping (`1..=7` vs `None` for player/rule layers), clamping and fail-closed
   validation, strict monotonic timestamp advancement and `u64::MAX` overflow checks, and
   antisymmetric `(timestamp, effect_id)` tie-breaking.
2. **Dependency cycle-step bounds and deterministic cycle breaking**:
   Verifies `clamp_cycle_step_cap_pure` and fail-closed `CycleStepCapExhausted` errors,
   input-order invariance of `three_way_layer4_cycle()` and `multi_layer_three_way_cycle_stress()`,
   presence of cycle-break records, and fail-closed `DuplicateEffectId` rejection.
3. **Canonical judge fixtures and showcase determinism**:
   Verifies input-order-invariant 16-hex-char digests on `humility_and_opalescence`,
   `blood_moon_and_urborg`, and `dryad_and_blood_moon`, plus repeat equality and serde JSON
   round-tripping of `run_layer_dependency_solver_showcase()`.
