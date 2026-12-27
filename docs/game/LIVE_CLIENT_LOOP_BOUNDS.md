# `ef-live-client-loop` Tick and Input Queue Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-live-client-loop/src/client_tick_and_input_queue_bounds.rs`.

## Reused Crate Definitions

- `crate::driver::DEFAULT_FRAME_DELTA_TICKS` (`16`) as `FIXED_STEP_TICKS`

## Guarantees

1. **Spiral-of-Death Tick Accumulator Guard**: `step_fixed_timestep_pure` clamps
   accumulated ticks into `[0, MAX_ACCUMULATOR_TICKS]` (`250`), caps per-frame catch-up
   steps at `MAX_STEPS_PER_FRAME` (`16`), tracks exact dropped delta ticks, and conserves
   `steps_executed * clamped_step + accumulator_ticks == clamped_total_ticks`.
2. **Monotonic Tick Sequence Counter**: `advance_tick_sequence` uses checked addition and
   fails closed on `u64` overflow with `TickSequenceExhausted`.
   `check_tick_sequence_monotonic` rejects any `next < previous` regression.
3. **Bounded Input Queue Ring**: `InputQueueRingState` enforces capacity in
   `1..=MAX_INPUT_QUEUE_CAP` (`256`), keeps `head < capacity` and `len <= capacity`, fails
   closed on full `push_back` / empty `pop_front`, and counts dropped entries under
   `push_overwrite_oldest`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`CLIENT_LOOP_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_fixed_timestep_spiral_guard_and_monotonic_seq`
- `kani_input_queue_ring_bounds_and_conservation`
