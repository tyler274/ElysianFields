# G140 Mobile Touch Shell QA Report

## Scope

- Crate: `ef-mobile-touch-shell`
- Owned test file: `crates/ef-mobile-touch-shell/tests/g140_mobile_touch_shell_qa_tests.rs`
- Owned doc file: `docs/game/G140_MOBILE_TOUCH_SHELL_QA.md`
- Source edits: none

## Verified Invariants

1. **Safe-Area Clamping, Tap-Target Enforcement, and Bounds Digest**
   - Verified `clamp_safe_area_and_viewport_pure` at `u32::MAX` and `0x0` viewport extremes with
     non-negative origins and overflow-free bounds.
   - Verified `enforce_min_tap_target_pure` expands undersized hitboxes to at least
     `MIN_THUMB_TARGET_PX` (44 px) inside notch-inset safe areas and saturates cleanly when the
     safe rect itself is smaller than 44 px.
   - Verified `clamp_rect_into_safe_area_pure` handles `i32::MIN`/`i32::MAX` origins and
     `safe_area_bounds_digest` is deterministic and sensitive to inset changes.
2. **Drag-to-Cast Hysteresis Deadzone and Swipe Velocity Bounds**
   - Verified `DragCastHysteresisConfig::normalized` repairs inverted thresholds monotonically.
   - Verified `clamp_swipe_velocity_pure` fails closed on `dt_ms == 0` and `max_velocity == 0`
     and saturates `u32::MAX` distances.
   - Verified full Schmitt-trigger transitions (`Idle -> Dragging -> HoldHysteresis ->
     CastArmed -> CommitCast / RejectVelocity / CancelToIdle`) including negative drags.
3. **Deterministic Shell Transitions, Mirroring, Breakpoints, and Showcase**
   - Verified `ActionHubPressed` hit-testing, active phase and enabled stop preservation across
     left/right handedness mirroring, and no-op idempotence for redundant handedness calls.
   - Verified all four responsive breakpoints (`PhonePortrait`, `PhoneLandscape`, `Tablet`,
     `FoldableUnfolded`), thermal throttling downgrade to `BatterySaver30`, pure-ASCII JSON
     round-trip, `state_digest()` determinism, and `showcase_mobile_touch_shell()` repeatability.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-mobile-touch-shell -- --check`
- `cargo clippy -j 2 -p ef-mobile-touch-shell --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-mobile-touch-shell --offline --locked`
- `cargo test -j 2 -p ef-mobile-touch-shell --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
