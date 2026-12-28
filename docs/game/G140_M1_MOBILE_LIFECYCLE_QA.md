# G140 M1 Mobile Lifecycle QA

Integration test suite for `m1-mobile-lifecycle` added in
`crates/m1-mobile-lifecycle/tests/g140_m1_mobile_lifecycle_qa_tests.rs`
(complementing `tests/lifecycle_and_memory_bounds_tests.rs` and
`tests/mobile_lifecycle_integration.rs`).

## Scope and Coverage

1. **Exhaustive 3x4 lifecycle transition matrix**
   - Checks every `(AppLifecycleState, AppLifecycleEvent)` pair to confirm
     `LifecycleController::transition` agrees identically with
     `validate_lifecycle_transition_pure`.
   - Verifies rejected transitions leave `state()`, `should_draw()`, and frame
     counters completely unmutated.
   - Verifies idempotent duplicate `ResumeForeground` in `Foreground` preserves
     counters cleanly.

2. **Suspend/resume render-gate bounds and memory-pressure/timeout clamping**
   - Exercises repeated `Foreground -> BackgroundPaused -> ProcessTerminated ->
     ColdLaunch` cycles verifying `frames_rendered_while_hidden() == 0` and exact
     conservation of rendered and suppressed ticks.
   - Verifies `MemoryPressureTier::ALL` downscales cache budgets monotonically
     to `0` across `0`, `1`, `CACHE_RETENTION_BPS_BASE`,
     `MAX_CACHE_BUDGET_BYTES`, and `u64::MAX`, with `from_rank` returning `None`
     above rank `3`.
   - Verifies exact `MIN_RESUME_TIMEOUT_MS`, `DEFAULT_RESUME_TIMEOUT_MS`, and
     `MAX_RESUME_TIMEOUT_MS` clamping and validation boundaries plus ASCII error
     formatting.

3. **Deterministic state-restore codec and `RecordId` bounds**
   - Verifies `RecordId::parse` rejects empty, 129-byte, whitespace, slash,
     colon, and non-ASCII inputs while accepting exact 128-byte identifiers.
   - Verifies `SavedScreenState::encode` is deterministic across repeated calls,
     round-trips cleanly via `decode`, rejects single-bit payload tampering with
     `ChecksumMismatch`, and rejects truncated frames with `TruncatedInput`.

## Observed Notes (No `src/` Changes)

- All domain state machines, pure bounds helpers, and the state-restore codec
  are pure Rust with `#![forbid(unsafe_code)]` at crate root.
- No duplicate hash helpers were added; checksum tamper coverage reuses
  `SavedScreenState::encode`/`decode`.
