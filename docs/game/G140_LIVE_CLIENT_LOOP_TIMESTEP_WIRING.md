# G140 Live Client Loop Timestep and Input Ring Wiring

## Scope

- `crates/ef-live-client-loop/src/client_tick_and_input_queue_bounds.rs`: derived
  `Serialize`/`Deserialize` on `FixedTimestepState` and `InputQueueRingState` and implemented
  `Default` for `InputQueueRingState` (`DEFAULT_INPUT_QUEUE_CAP`).
- `crates/ef-live-client-loop/src/driver.rs`: wired `#[serde(default)] timestep:
  FixedTimestepState` and `#[serde(default)] input_ring: InputQueueRingState` into
  `LiveClientDriver` with read-only accessors (`timestep()`, `input_ring()`),
  `set_input_queue_capacity`, `step_frame_bounded`, `enqueue_bounded_input`, and
  `pop_bounded_input`. Existing `dispatch` and `step_frame` semantics and legacy JSON payloads
  remain backwards-compatible.
- `crates/ef-live-client-loop/tests/g140_live_client_loop_qa_tests.rs`: added
  `driver_wires_bounded_timestep_and_input_queue_ring_atomically`.

## Key Invariants

- `step_frame_bounded` checks `disconnected` and `paused` before mutating `timestep`, clamps
  spiral-of-death frame deltas to `MAX_ACCUMULATOR_TICKS`, executes `steps_executed` fixed-size
  steps, and preserves exact tick conservation.
- `enqueue_bounded_input` fails closed when the ring is full or when `dispatch` rejects the
  event without mutating ring accounting.
- `#[serde(default)]` preserves backwards-compatible deserialization of older serialized
  `LiveClientDriver` payloads.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-live-client-loop -- --check`
- `cargo clippy -j 2 -p ef-live-client-loop --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-live-client-loop --offline --locked`
- `cargo test -j 2 -p ef-live-client-loop --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room diff scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
