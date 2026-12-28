# G140.335 Audit and Hardening: `ef-live-settings`

Pure-ASCII audit and hardening of `crates/ef-live-settings/src/` covering zero-restart hot-apply diffing, VRAM/FPS estimator non-finite guards, `DecklistVisibility::Closed` fail-closed defaults, display revert timer safety, and pure-ASCII diagnostics.

## Findings & Fixes

1. **Pure-ASCII & panic hygiene (PASS)**: All 7 `src/*.rs` files are 100% pure ASCII with `#![forbid(unsafe_code)]` and zero `.unwrap()`/`.expect()`/`panic!`.
2. **Non-finite float diff blind spot in `requires_restart` (`src/settings.rs`, FIXED)**:
   - Previously `diff_display`, `diff_audio`, and `diff_ux` checked `(a - b).abs() > 1.0e-5`, which evaluated to `false` when either side was `NaN` or non-finite, silently omitting changed fields from the live application plan.
   - Added `float_changed(a, b)` handling `NaN`/`Inf` transitions explicitly (while treating two `NaN` values as unchanged) and wired it into `render_scale`, all 5 `audio.*_db` fields, and `ux.font_scale`.
3. **Extreme `measured_gpu_ms` / `measured_cpu_ms` overflow (`src/vram_estimator.rs`, FIXED)**:
   - In `estimate_frame_times_ms`, finite extreme inputs such as `f32::MAX` could multiply past `f32::MAX` into `f32::INFINITY`. Added `clamp_ms` clamping both outputs into `[0.5, 1_000.0]` and mapping non-finite values to `1_000.0`.
4. **Non-finite `RevertBannerView` remaining time (`src/bevy_plugin.rs`, FIXED)**:
   - Guarded `revert_guard.remaining_seconds()` with `rem.is_finite() && rem > 0.0` in `build_split_screen_ui_model` so non-finite remaining values cannot leak `u32::MAX` seconds into UI banners.
5. **Fail-closed defaults & revert guard verified (PASS)**:
   - Both `GameSettingsV1::default()` and `HotReloadSettingsSnapshot::default()` default to `DecklistVisibility::Closed`.
   - `DisplayRevertGuard` falls back to `15.0 s` on invalid timeout, preserves original `previous` across chained edits, rejects negative/`NaN`/`Inf` `dt_s` without mutating state, and reverts cleanly on expiry.

## Files Changed

- `crates/ef-live-settings/src/settings.rs`: added `float_changed` across float diff fields.
- `crates/ef-live-settings/src/vram_estimator.rs`: finite `[0.5, 1_000.0]` frame-time clamping in `estimate_frame_times_ms`.
- `crates/ef-live-settings/src/bevy_plugin.rs`: `rem.is_finite()` guard in `build_split_screen_ui_model`.
- `crates/ef-live-settings/tests/g140_live_settings_audit_tests.rs`: 3 regression tests covering non-finite diffs, extreme estimator inputs, fail-closed `DecklistVisibility::Closed` defaults, revert guard invalid `dt_s`, and pure-ASCII diagnostics.
- `docs/game/G140_LIVE_SETTINGS_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-live-settings -- --check`: PASS
- `cargo clippy -j 2 -p ef-live-settings --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 1.38s)
- `cargo test -j 2 -p ef-live-settings --lib --test g140_live_settings_audit_tests --test live_settings_tests --test dlss5_hot_reload_and_vram_budget_tests --offline --locked`: PASS (13/13: lib 0/0, `dlss5_hot_reload_and_vram_budget_tests` 2/2 [0.00s], `g140_live_settings_audit_tests` 3/3 [0.00s], `live_settings_tests` 8/8 [0.00s]; build 2.51s)
- `python3 scripts/check_wall.py`: PASS (`3279 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`, `fnv1a_fn=93`, `sha256_fn=17`, `decklist_visibility_enum=2`)
- Clean-room diff scan: PASS (`CLEAN_ROOM_DIFF_OK added_lines=134`)
