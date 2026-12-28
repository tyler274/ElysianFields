# M1 Mobile Lifecycle Transition and Memory Bounds

Pure-integer, zero-float, `wasm32`-clean bounds module added to
`crates/m1-mobile-lifecycle/src/lifecycle_and_memory_bounds.rs`.

## Scope and Constants

- Reuses `AppLifecycleState`, `AppLifecycleEvent`, and `LifecycleTransitionError` from `lifecycle.rs`.
- Base cache budget ceiling: `MAX_CACHE_BUDGET_BYTES = 512 MiB` (`536_870_912` bytes).
- Memory pressure retention basis points: `Nominal = 10_000`, `Moderate = 6_000`, `Severe = 2_500`, `Critical = 0`.
- Resume timeout bounds: `MIN_RESUME_TIMEOUT_MS = 100`, `DEFAULT_RESUME_TIMEOUT_MS = 3_000`, `MAX_RESUME_TIMEOUT_MS = 30_000`.
- Zero floating-point math, zero unordered maps, zero wall-clock APIs, zero PRNG, `#![forbid(unsafe_code)]`.

## Guarantees

1. **Fail-Closed Lifecycle Transitions** (`validate_lifecycle_transition_pure`, `allows_render_in_state_pure`):
   - Permits rendering strictly while in `Foreground`.
   - Rejects invalid transitions including non-cold-launch exits from `ProcessTerminated` and `ColdLaunch` from live states.
2. **Monotonic Memory-Pressure Downscaling** (`scale_cache_budget_for_pressure_pure`):
   - Higher `MemoryPressureTier` rank always yields a cache budget less than or equal to lower pressure, and `Critical` yields `0`.
3. **Resume Timeout Clamping** (`clamp_resume_timeout_ms_pure`, `validate_resume_timeout_ms_pure`):
   - Enforces `[100, 30_000]` ms with typed `LifecycleBoundsError` on out-of-range inputs.

## Kani Harnesses

Two unconditional, zero-escape `#[cfg(kani)]` proof harnesses:

- `proof_lifecycle_transitions_fail_closed_and_render_gate`
- `proof_memory_pressure_budget_monotonic_and_timeout_bounds`
