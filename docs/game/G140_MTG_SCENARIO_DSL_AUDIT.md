# G140 Audit: `ef-mtg-scenario-dsl`

- **Crate**: `crates/ef-mtg-scenario-dsl`
- **Branch**: `feat/g140-mtg-scenario-dsl-audit`
- **Scope**: `src/` hardening + pure-ASCII cleanup + focused audit regression test suite (zero `Cargo.toml` / `Cargo.lock` changes).

## Findings and Fixes

1. **Unbounded loop & step-list execution (`src/dsl.rs`)**:
   - `ScenarioStep::AdvancePhase { steps }` previously iterated `0..*steps` without an upper bound, allowing a deserialized script with a huge `steps` value to stall indefinitely.
   - `ScenarioBuilder::execute_with_engine` now enforces `MAX_SCENARIO_STEPS` (`4_096`) on both `AdvancePhase` and total executed scenario steps, recording a `ScenarioAssertionFailure` and failing closed instead of hanging.

2. **Outcome digest delimiter ambiguity (`src/dsl.rs`)**:
   - `compute_outcome_digest` previously concatenated `id`, `name`, `category`, and `cr_refs` using raw `|` delimiters without length prefixes.
   - Switched string fields in `compute_outcome_digest` and `merge_extra_assertions` to length-prefixed framing (`write_len_prefixed_field`).

3. **Unbounded `LoopDetector` window and cross-zone hash boundary (`src/loop_guard.rs`, `src/lib.rs`)**:
   - Added `pub const MAX_LOOP_WINDOW: usize = 4_096;` (re-exported from `lib.rs`) and clamped `LoopDetector::new(max_window)` to `2..=MAX_LOOP_WINDOW`.
   - `LoopDetector::observe` now clamps `self.max_window` on every call and evicts with a `while` loop so deserialized detectors with tampered `max_window` cannot grow unboundedly.
   - `LoopStateFingerprint::from_engine` now hashes `objects.len()` before each zone's object IDs to prevent cross-zone boundary ambiguity.

4. **Non-ASCII doc glyph (`src/dsl.rs`)**:
   - Replaced `U+2013` en dash in `ScenarioCategory::LayersAndDeps` doc comment (`1-7d`) with ASCII `-`. All 6 `src/*.rs` files are now strictly pure ASCII.

5. **Verified invariants**:
   - `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
   - Zero `unwrap()` / `expect()` / `panic!` in `dsl.rs`, `loop_guard.rs`, `suite.rs`, and `scenario_step_and_assertion_bounds.rs` (`tournament_scenarios.rs` contains only static built-in scenario definitions).
   - Zero forbidden spoiler tokens or absolute paths across all 6 `src/*.rs` files.
   - Canonical `ef_core::digest::fnv1a_64_update` reused throughout (zero new local hash helpers).
   - Both unconditional zero-escape `#[cfg(kani)]` harnesses in `scenario_step_and_assertion_bounds.rs` remain untouched.

## Verification

Added `crates/ef-mtg-scenario-dsl/tests/g140_mtg_scenario_dsl_audit_tests.rs` (4 tests) covering `LoopDetector` window clamping (including tampered JSON), `AdvancePhase` and step-list caps, collision-resistant outcome digests, and pure-ASCII / spoiler-safe metadata across all 40 tournament scenarios.
