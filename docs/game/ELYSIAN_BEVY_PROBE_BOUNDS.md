# Elysian Bevy Probe Tick & Delta Bounds

Module: `elysian_bevy_probe::bevy_probe_tick_and_delta_bounds`

## Invariants

1. **Probe tick-count ceiling clamping (`1..=MAX_PROBE_TICKS`)**:
   - `clamp_probe_tick_cap_pure` idempotently clamps tick caps into `1..=10_000` (`DEFAULT_PROBE_TICK_CAP = 240`).
   - `validate_probe_tick_count_pure` rejects zero ticks and counts exceeding the clamped cap.
2. **Frame-delta microsecond clamping (`1..=100_000` us)**:
   - `clamp_frame_delta_us_pure` and `validate_frame_delta_us_pure` bound frame deltas between `1 us` and `100 ms` (`DEFAULT_FRAME_DELTA_US = 16_667`).
3. **Cumulative runtime overflow safety**:
   - `checked_accumulate_runtime_us_pure` uses checked `u64` addition and fails closed on overflow or budget exceedance.
   - `ProbeTickClockState::step_tick_pure` enforces both tick and runtime ceilings (`<= 3_600_000_000 us`) atomically.

## Verification

- Integration tests cover tick caps, frame-delta bounds, `u64::MAX` overflow safety, and exact runtime exhaustion.
- `BEVY_PROBE_BOUNDS_KANI_HARNESS_COUNT = 2` unconditional zero-escape `#[cfg(kani)]` harnesses verify tick/delta clamping and runtime accumulation.
- The crate and module enforce `#![forbid(unsafe_code)]`, pure integer math, zero unordered maps, zero clocks or randomness, and `wasm32-unknown-unknown` compatibility.
