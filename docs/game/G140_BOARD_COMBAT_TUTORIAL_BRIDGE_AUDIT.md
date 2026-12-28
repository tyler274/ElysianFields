# G140.290 Audit and Hardening: `g125_board_combat_tutorial_bridge`

Pure-ASCII audit and hardening of `crates/ef-arena-bevy-gui/src/g125_board_combat_tutorial_bridge.rs` covering pure-ASCII text, non-finite layout/combat values, clean resets between tutorial chapters and matches, stale derived state clearing on error, and `B0004` hierarchy hygiene.

## Findings

1. **Pure-ASCII & clean-room hygiene (PASS)**: All 369 original lines of `g125_board_combat_tutorial_bridge.rs`, all 171 lines of `g125_board_combat_tutorial_bridge_tests.rs`, and the three upstream G125 modules (`commander_onboarding_lessons.rs`, `commander_weather_and_escrow.rs`, `kinetic_combat_juice.rs`) are 100% pure ASCII with zero `unsafe`, zero em dashes, zero local paths, and zero gated tokens.
2. **`B0004` hierarchy hygiene (PASS)**: `G125BoardCombatTutorialBridgePlugin` operates purely on `G125BoardCombatTutorialState` and spawns zero entities, zero `with_children`, and zero `ChildOf` UI hierarchies.
3. **Non-finite `rain_intensity` sanitization (FIXED)**:
   - Previously `sync_g125_board_and_combat_system` computed `(director.current.rain_intensity.clamp(0.0, 1.0) * 10_000.0) as u16`, letting `f32::NAN` rely on saturating float-to-int cast and turning `f32::INFINITY` into full storm (`10_000` bps).
   - Added and re-exported `sanitize_rain_intensity_bps(rain_intensity: f32) -> u16`, which maps non-finite (`NaN`, `+Inf`, `-Inf`) and non-positive values to `0`, clamps finite values to `[0.0, 1.0]`, and converts via `.round() as u16`.
   - Fixed-point combat choreography math (`thunder_delay_ms_from_distance`, `build_commander_lightning_cue`) uses clamped `u16`/`u32` arithmetic with zero overflow.
4. **Stale derived state on validation error (FIXED)**:
   - `sync_g125_board_and_combat_system` previously kept the old `state.board_bundle` if `build_commander_weather_escrow_bundle` returned `Err(...)`. It now assigns `state.board_bundle = build_commander_weather_escrow_bundle(...).ok();`.
   - `G125BoardCombatTutorialState::refresh_rule0_diff` now clears `self.rule0_diff = None` and sets `self.dirty = true` on `Err(...)` so failed Rule-0 validation never leaves a stale diff report cached.
5. **Clean match and tutorial chapter resets (FIXED)**:
   - Added `G125BoardCombatTutorialState::reset_for_new_match(&mut self)` to clear per-match state (`seat_statuses`, `token_stacks`, `board_bundle`, `combat_plan`, `rule0_overrides`, `visibility_override`, `rule0_diff`, `last_gauntlet_replay`, `tick_count`) and reset `combat_request` (sharing `default_combat_request` with `Default::default()`), while preserving `reduced_motion` (and `combat_request.motion_mode`), `viewer_seat`, `weather_kind`, `rule0_preset`, `starter_deck_cards`, and onboarding progress.
   - Added `G125BoardCombatTutorialState::reset_tutorial_track(&mut self)` to clear completed/skipped lesson masks while retaining unloseable `starter_decks_intact` and `learned_designs_retained`.
   - Both methods recompute `snapshot_digest` immediately and leave `dirty = true` so the next `Update` tick rebuilds fresh bundles.

## Files Changed

- `crates/ef-arena-bevy-gui/src/g125_board_combat_tutorial_bridge.rs`: added `sanitize_rain_intensity_bps`, `reset_for_new_match`, `reset_tutorial_track`, shared `empty_seat_statuses`/`default_combat_request` helpers, and stale-state clearing on error.
- `crates/ef-arena-bevy-gui/src/lib.rs`: re-exported `sanitize_rain_intensity_bps`.
- `crates/ef-arena-bevy-gui/tests/g140_board_combat_tutorial_bridge_audit_tests.rs`: 4 regression tests covering non-finite rain sanitization, stale-state clearing on invalid `viewer_seat` and Rule-0 errors, match/tutorial resets with deterministic digest, zero-entity `B0004` hygiene, and pure-ASCII labels.
- `docs/game/G140_BOARD_COMBAT_TUTORIAL_BRIDGE_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 3.33s)
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_board_combat_tutorial_bridge_audit_tests --test g125_board_combat_tutorial_bridge_tests --offline --locked`: PASS (7/7: `g125_board_combat_tutorial_bridge_tests` 3/3, `g140_board_combat_tutorial_bridge_audit_tests` 4/4; build 3m 44s)
- `python3 scripts/check_wall.py`: PASS (`3239 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
- Clean-room diff scan: PASS (`CLEAN_ROOM_DIFF_OK added_lines=346`)
