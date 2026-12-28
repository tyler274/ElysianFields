# G140.252: `elysian-bevy-probe` QA Verification

## Scope
Integration QA suite in `crates/elysian-bevy-probe/tests/g140_elysian_bevy_probe_qa_tests.rs` exercising the public API of `elysian-bevy-probe` with zero source edits and zero new dependencies.

## Verified Invariants
- **Probe Route Validation and Headless Plugin Scheduling**:
  - `is_valid_probe_route` accepts `/elysianfields` and `/elysianfields/probe` while rejecting `/` and foreign prefixes.
  - `build_headless_probe_app` initializes `TranscriptModel`, spawns a single `TranscriptViewNode` with `accesskit::Role::Document`, advances `ProbeState` cleanly (`Booting -> Streaming -> Settled`), and keeps `Text` and `AccessibilityNode` values synchronized.
- **Deterministic Output Across Repeated Runs**:
  - Repeated headless runs produce identical `Text`, `AccessibilityNode` value, and `chunks_received` count.
- **Tick-Clock and Frame-Delta Bounds**:
  - `clamp_probe_tick_cap_pure`, `validate_probe_tick_count_pure`, `clamp_frame_delta_us_pure`, `validate_frame_delta_us_pure`, and `checked_accumulate_runtime_us_pure` enforce inclusive bounds and fail closed on zero ticks, cap overrun, out-of-range deltas, and `u64` overflow.
  - `ProbeTickClockState::step_tick_pure` clamps `0` us deltas to `MIN_FRAME_DELTA_US` (`1` us) and rejects ticks past `tick_cap`.
