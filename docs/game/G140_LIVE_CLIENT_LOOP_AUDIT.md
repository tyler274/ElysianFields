# G140 Live Client Loop Audit (`ef-live-client-loop`)

Scope: Audit and harden `crates/ef-live-client-loop/src/` covering the fixed-timestep
accumulator, bounded input queue ring buffer, disconnect/exit transient cleanup,
deserialization bounds, and pure-ASCII diagnostics.

## Findings & Fixes

1. **`InputQueueRingState` deserialization invariant bypass (`src/client_tick_and_input_queue_bounds.rs`)**
   - `InputQueueRingState` previously derived `Deserialize` directly without validating
     private fields. Malformed JSON with `capacity == 0`, `capacity > MAX_INPUT_QUEUE_CAP`,
     `head >= capacity`, or `len > capacity` bypassed `InputQueueRingState::new` and could
     cause a divide-by-zero panic in `tail_index()` (`self.len % self.capacity`).
   - Fix: Added `#[serde(try_from = "RawInputQueueRingState")]` with `TryFrom` enforcing
     `MIN_INPUT_QUEUE_CAP..=MAX_INPUT_QUEUE_CAP`, `head < capacity`, and `len <= capacity`.
   - Added `InputQueueRingState::clear()` and `FixedTimestepState::clear_accumulator()` to
     clear transient buffers while preserving ring capacity and monotonic sequence counters.
   - Added `ClientLoopBoundsError::InvalidQueueState`.

2. **`LiveClientDriver::step_frame_bounded` desync on unclamped `fixed_step_ticks` (`src/driver.rs`)**
   - Previously `step_frame_bounded` called `self.timestep.advance_frame(raw_delta_ticks)`
     (which clamps internally to `1..=MAX_FIXED_STEP_TICKS`) and then passed the raw
     `self.timestep.fixed_step_ticks` to `self.step_frame(...)`. A deserialized `0` or
     oversized value caused `step_frame(0)` to fail with `ClientError::ZeroFrameDelta`
     after `self.timestep` had already been mutated.
   - Fix: Clamp `step = clamp_fixed_step_ticks(self.timestep.fixed_step_ticks)`, normalize
     `self.timestep.fixed_step_ticks = step` after `advance_frame` succeeds, and pass `step`
     to `self.step_frame(step)`.

3. **Stale accumulator ticks and buffered inputs across `Disconnect` / `ExitToTitle` (`src/driver.rs`)**
   - Previously `LiveClientDriver::dispatch` cleared `ClientSessionState` flags on
     `Disconnect` and `ExitToTitle` without clearing `self.timestep.accumulator_ticks` or
     `self.input_ring`.
   - Fix: After `self.state.apply(event)?` succeeds on `Disconnect` or `ExitToTitle`, call
     `self.timestep.clear_accumulator()` and `self.input_ring.clear()`. Rejected duplicate
     `Disconnect` events fail closed before cleanup runs.

4. **Unbounded / non-ASCII diagnostic strings (`src/screen_fsm.rs`, `src/driver.rs`, `src/lib.rs`)**
   - Added `MAX_DIAG_BYTES` (`256`) and `sanitize_ascii_bounded` mapping non-ASCII and ASCII
     control characters to `'?'` and capping byte length.
   - Applied `sanitize_ascii_bounded` to `ClientEvent::Disconnect { reason }` and all
     `ClientError::Serialization(...)` error-mapping sites in `src/driver.rs`.

## Verified Clean

- Zero floats (`f32`/`f64`) anywhere in `src/` (pure-integer fixed-timestep arithmetic, no
  non-finite `dt` exposure).
- `#![forbid(unsafe_code)]`, zero non-ASCII bytes, zero `.unwrap()` or `panic!` calls in
  non-test production logic (only documented `.expect(...)` in `run_live_client_loop_showcase`).
- Zero-escape Kani harnesses in `client_tick_and_input_queue_bounds.rs` remain intact.

## Verification

- Added `crates/ef-live-client-loop/tests/g140_live_client_loop_audit_tests.rs` (4 tests).
- Verified offline locked gates: `cargo fmt --check`, `cargo clippy --lib --tests -D warnings`,
  focused `cargo test`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet`,
  and clean-room diff scan.
