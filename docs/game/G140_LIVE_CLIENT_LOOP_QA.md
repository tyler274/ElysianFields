# G140 Live Client Loop QA

Integration test suite for `ef-live-client-loop` added in
`crates/ef-live-client-loop/tests/g140_live_client_loop_qa_tests.rs`
(complementing existing unit tests in `src/lib.rs` and
`tests/client_tick_and_input_queue_bounds_tests.rs`).

## Scope and Coverage

1. **Fixed-timestep clamping and tick conservation**
   - Verifies `clamp_u32`, `clamp_u64`, and `clamp_usize` boundary clamping.
   - Verifies `FixedTimestepState::new` clamps out-of-range step sizes to
     `[MIN_FIXED_STEP_TICKS, MAX_FIXED_STEP_TICKS]`.
   - Exercises fractional remainder carryover across uneven frame deltas.
   - Verifies repeated spiral-of-death spikes cap `clamped_total_ticks` at
     `MAX_ACCUMULATOR_TICKS`, cap `steps_executed` at `MAX_STEPS_PER_FRAME`, and
     saturate `dropped_delta_ticks` cleanly.
   - Verifies `TickSequenceExhausted` leaves `FixedTimestepState` unmutated.
   - Checks `steps_executed * step + accumulator_ticks == clamped_total_ticks`
     across step sizes `1`, `16`, `100`, and `MAX_FIXED_STEP_TICKS`.

2. **Input queue ring bounds**
   - Verifies `with_clamped_capacity` clamps `0` and `usize::MAX`.
   - Covers unit-capacity (`capacity = 1`) push, full-reject rollback,
     overwrite-oldest, pop, and empty-reject rollback.
   - Runs a multi-wrap overwrite stress cycle (`DEFAULT_INPUT_QUEUE_CAP = 64`
     plus `100` overwrites) checking `head`, `len`, `dropped_events`, and exact
     FIFO wrapped drain order.

3. **Reconnect, pause, and desync-safety gating**
   - Verifies distinct disconnect reasons yield distinct FNV-1a digests.
   - Verifies blocked events while disconnected (`NavigateTo`, `StartSession`,
     `ResumeSession`, `PopBack`, `StepFrame`, duplicate `Disconnect`) fail
     closed without mutating state or digest.
   - Verifies `Reconnect` clears disconnect only and preserves a stacked pause
     so stepping remains rejected with `StepWhilePaused` until
     `ResumeFromPause`.
   - Verifies `ExitToTitle` clears stacked session, history, pause, and
     disconnect state.

4. **Deterministic replay digest stability**
   - Verifies identical `ClientEvent` sequences produce identical frame digest
     histories and final digest without inflating `transition_count` on steps.
   - Verifies different step splits (`[16, 16]` vs `[32]`) diverge.
   - Verifies `LiveClientDriver::final_digest` binds `player_name` and
     `guidance_enabled`, and `LiveClientDriver::to_json` round-trips cleanly.

## Observed API Boundaries (No `src/` Changes)

- `ClientSessionState` models transport disconnect/reconnect gating and
  deterministic state digests, but exposes no dedicated checksum-mismatch or
  resync-snapshot rollback event in `ClientEvent`.
- `FixedTimestepState` and `InputQueueRingState` live in a standalone pure
  bounds module and are not yet coupled directly into `LiveClientDriver` frame
  stepping.
