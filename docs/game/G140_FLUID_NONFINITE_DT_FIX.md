# G140 Fluid Non-Finite dt Fix

Scope: `crates/avian-fluid-sim` (zero `Cargo.toml`, `Cargo.lock`, or rules edits).

## Root Cause

`step_character_runoff` previously called `clamp_finite(dt_s, 0.0, 0.25)`, which mapped `f32::INFINITY` to `0.25` seconds instead of rejecting it. Passing `dt_s = +Inf` therefore replenished film mass, transported rivulets, and emitted droplets, diverging from `DfsphSolver::step`.

## Fix

- Added an early `if !dt_s.is_finite() || dt_s <= 0.0 { return Vec::new(); }` guard in `crates/avian-fluid-sim/src/character_runoff.rs` followed by `let dt = dt_s.min(0.25);` (matching `DfsphSolver::step` semantics).
- Tightened `crates/avian-fluid-sim/tests/g140_avian_fluid_sim_qa_tests.rs` to assert `droplets.is_empty()` and unchanged `state` across `[0.0, -0.05, NaN, +Inf, -Inf]`.
