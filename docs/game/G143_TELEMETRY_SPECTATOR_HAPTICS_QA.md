# Wave G143 Telemetry, Spectator, and Haptics QA (`DAB-3041`)

Targeted QA audit across `ef-arena-telemetry-hud`,
`ef-spectator-broadcast-ui`, and `ef-tabletop-audio-haptics` on branch
`feat/g143-telemetry-spectator-haptics-qa` (base `05cca8b7`). Zero
`Cargo.toml`, `Cargo.lock`, production source, or rules edits were made; zero
blocking bugs were uncovered.

## New Test Suites

1. `crates/ef-arena-telemetry-hud/tests/g143_telemetry_hud_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `ring_window_fifo_bounds_percentiles_and_alert_tier_clamping`: validates
     `clamp_telemetry_window_cap_pure`, `window_push_len_pure`, FIFO wrap
     eviction inside `TelemetryRingWindow::new_clamped(4)`, non-decreasing
     integer percentile ordering, `enforce_percentile_ordering_pure`, and
     monotonic `FrameBudgetAlertTier` classification across exact microsecond
     thresholds.
   - `telemetry_reports_reject_out_of_bounds_inputs_and_stay_ascii_deterministic`:
     verifies out-of-range token count and hesitation rejections, pure-ASCII
     hints/labels across all 5 `ColorVisionProfile` values, and deterministic
     digests.

2. `crates/ef-spectator-broadcast-ui/tests/g143_spectator_privacy_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `anti_snipe_ring_bounds_monotonicity_and_delay_clearance`: rejects `0` /
     oversized capacities, excessive delay ticks, and non-monotonic frame ticks;
     verifies ring eviction counting and exact `is_frame_delay_cleared`
     boundaries.
   - `closed_decklist_zero_leak_projection_and_ticker_spoiler_scrubbing`: checks
     pre-delay `None` gating, zero canary leaks under `HostValidationOnly` /
     `DelayRedacted`, commander-only reveal under `RevealCommandersOnly`,
     exact Hamilton BPS normalization (`sum == TOTAL_WIN_PROB_BPS`), and
     Book 1-4B ticker scrubbing vs Book 5A+ unlock.

3. `crates/ef-tabletop-audio-haptics/tests/g143_tabletop_haptics_qa.rs`
   (`#![forbid(unsafe_code)]`, 2 tests):
   - `haptic_pulse_clamping_reduced_ceiling_and_cooldown_throttle`: verifies
     duration clamping at `MAX_HAPTIC_DURATION_MS` (`500 ms`), BPS clamping
     (`BPS_SCALE` vs `REDUCED_HAPTICS_CEILING_BPS`), cooldown bounds
     (`40..=5_000 ms`), mute suppression, cooldown throttling, and fail-closed
     clock rollback protection.
   - `sfx_polyphony_pool_priority_stealing_and_showcase_determinism`: validates
     `BoundedSfxPolyphonyPool` free allocation, `DroppedCapFull` on equal/lower
     priority saturation, `Stolen` eviction on strictly higher priority,
     `sfx_pool_digest`, and deterministic showcase digests.

## Audit Note

- `ef-arena-telemetry-hud` uses 100% pure-integer microsecond frame timings
  and integer basis points (zero floating-point values), so `NaN`/`Infinity`
  frame-time inputs cannot enter its APIs.

## Verification Gates

Executed via `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-arena-telemetry-hud -p ef-spectator-broadcast-ui -p ef-tabletop-audio-haptics -- --check`: pass
- `cargo clippy -j 2 --offline --locked -p ef-arena-telemetry-hud -p ef-spectator-broadcast-ui -p ef-tabletop-audio-haptics --all-targets -- -D warnings`: pass (`0` warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-telemetry-hud -p ef-spectator-broadcast-ui -p ef-tabletop-audio-haptics --lib --tests`: pass (`112/112` total, `0` failed, `0` ignored)
  - `ef-arena-telemetry-hud`: `32/32` (lib `19`, `bevy_plugin_tests` `0`, `g140_arena_telemetry_hud_audit_tests` `4`, `g140_arena_telemetry_hud_qa_tests` `4`, `g143_telemetry_hud_qa` `2`, `telemetry_window_and_frame_budget_bounds_tests` `3`)
  - `ef-spectator-broadcast-ui`: `36/36` (lib `0`, `anti_snipe_and_caster_guard_tests` `3`, `broadcast_ui` `19`, `commander_broadcast_overlay_tests` `2`, `g140_spectator_broadcast_ui_audit_tests` `4`, `g140_spectator_broadcast_ui_qa_tests` `3`, `g141_spectator_broadcast_qa` `3`, `g143_spectator_privacy_qa` `2`)
  - `ef-tabletop-audio-haptics`: `44/44` (lib `0`, `bevy_plugin_tests` `0`, `director_tests` `28`, `g140_tabletop_audio_haptics_audit_tests` `1`, `g140_tabletop_audio_haptics_qa_tests` `4`, `g141_haptics_qa` `3`, `g143_tabletop_haptics_qa` `2`, `haptic_pulse_and_sfx_polyphony_bounds_tests` `2`, `weather_lapidary_spatial_cues_tests` `4`)
- `python3 scripts/check_wall.py`: pass (`3723 file(s) scanned, 0 violations`)
