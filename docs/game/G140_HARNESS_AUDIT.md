# G140 Deep Audit: `ef-harness`

Scope: both source files under `crates/ef-harness/src/` (`lib.rs`, `harness_trial_and_budget_bounds.rs`). Zero edits to `Cargo.toml`, `Cargo.lock`, or existing `#[cfg(kani)]` harnesses.

## Findings & Fixes Applied

1. **Pre-Round Cancellation, Cross-Workspace Tool Guard & Tool-Call Cap (`src/lib.rs`)**:
   - `AgentLoop::run_turn_attempt` did not check `cancel.is_cancelled()` before entering `provider.execute_round(...)` or before each `tool.execute(&call)`. Added cooperative cancellation checks at both points returning `TurnExecutionOutcome::StoppedMidStream` with `"harness.turn.cancelled"` telemetry.
   - `AgentLoop::run_turn_attempt` forwarded `call.workspace_id` from untrusted model output straight into `tool.execute(&call)` without verifying it matched `context.workspace_id`. Added a fail-closed `ToolError::AccessDenied` guard when `call.workspace_id != context.workspace_id`.
   - Added `MAX_TOOL_CALLS_PER_ROUND = 16` rejecting oversized per-round `ToolCalls` batches with `ProviderError::NonRetryableRejection`.
   - Added `MAX_TELEMETRY_SPANS = 4_096` (with `push_telemetry` oldest-entry eviction) and `MAX_RECORDED_REQUESTS = 256` on `StubProvider` to prevent unbounded growth in long-running loops.

2. **Truncating Cast in Exhaustion Error (`src/harness_trial_and_budget_bounds.rs`)**:
   - `HarnessTrialAccounting::record_trial` cast `self.executed() as u32` when reporting `TrialBudgetExhausted`, which would wrap to `0` on a tampered deserialized state (`passed = u32::MAX, failed = 1`). Replaced with `u32::try_from(self.executed()).unwrap_or(u32::MAX)`.
   - Left both zero-escape `#[cfg(kani)]` harnesses untouched.

3. **Clean-Room Check**:
   - `#![forbid(unsafe_code)]` at crate root, pure ASCII across both `src/*.rs` files, zero `.unwrap()`/`.expect()`/`panic!`/`unsafe`, zero literal gated tokens, zero absolute paths, and zero AI attribution.

## Regression Tests Added

`crates/ef-harness/tests/g140_harness_audit_tests.rs` (4 tests):
- `pre_cancelled_token_stops_before_calling_provider`
- `tool_call_workspace_mismatch_and_per_round_cap_fail_closed`
- `telemetry_and_stub_transcripts_stay_bounded`
- `trial_accounting_exhausted_error_saturates_instead_of_truncating`
