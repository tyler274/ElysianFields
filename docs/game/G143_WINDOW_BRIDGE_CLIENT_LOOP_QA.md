# G143.8 Window Bridge and Client Loop QA

## Scope
Wave `G143.8` audits and adds targeted pure-Rust regression tests across
`ef-live-window-bridge` and `ef-live-client-loop` without modifying
`Cargo.toml`, `Cargo.lock`, or runtime behavior.

## Added Tests
- `crates/ef-live-window-bridge/tests/g143_live_window_bridge_qa.rs`
  - Verifies AccessKit HUD landmarks (`HUD_ROOT_NODE_ID`, `HUD_STATUS_NODE_ID`,
    `HUD_WCAG_NODE_ID`, `HUD_SKIP_NODE_ID`, `HUD_LIST_NODE_ID`, and per-action
    node IDs), focus tracking, and deterministic snapshot summaries.
  - Verifies `0 ms` instant tactical skip across explicit `InstantSkip`,
    gamepad `West`, and touch `DoubleTapSkip`, plus mode switching via
    `Digit1..Digit4` and assistive WCAG color-vision cycling.
  - Verifies out-of-range pointer hitbox safety, disabled-action click
    handling, DPI/resize clamping, and `scaled_pixel_dimension_pure`.
  - Verifies deterministic `run_live_window_bridge_showcase()` invariants.
- `crates/ef-live-client-loop/tests/g143_live_client_loop_qa.rs`
  - Verifies fixed-timestep spiral-of-death clamping (`u64::MAX` delta),
    overflow-safe `advance_tick_sequence`, monotonic tick regression rejection,
    and `FixedTimestepState::clear_accumulator`.
  - Verifies `InputQueueRingState` capacity bounds, wrap-around, full-queue
    rejection, and oldest-overwrite drop accounting.
  - Verifies `ClientSessionState` pause/resume/disconnect/reconnect lifecycle
    guards and deterministic digest transitions.
  - Verifies deterministic `run_live_client_loop_showcase()` parity.

## Notes
- No blocking defects uncovered in audited paths.

## Verification
- Offline verification results (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):
  - `cargo fmt -p ef-live-window-bridge -p ef-live-client-loop -- --check`: PASS
  - `cargo clippy -j 2 --offline --locked -p ef-live-window-bridge -p ef-live-client-loop --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test -j 2 --offline --locked -p ef-live-window-bridge -p ef-live-client-loop --lib --tests`: PASS (75/75)
    - `ef-live-client-loop`: 34/34 (lib 18, `client_tick_and_input_queue_bounds_tests` 3, `g140_live_client_loop_audit_tests` 4, `g140_live_client_loop_qa_tests` 5, `g143_live_client_loop_qa` 4)
    - `ef-live-window-bridge`: 41/41 (lib 4, `bridge_tests` 22, `event_queue_and_resize_bounds_tests` 2, `g140_live_window_bridge_audit_tests` 5, `g140_live_window_bridge_qa_tests` 4, `g143_live_window_bridge_qa` 4)
  - `python3 scripts/check_wall.py`: PASS (3713 files scanned, 0 violations)
  - Clean-room scan: PASS (0 violations across all 3 added files)
