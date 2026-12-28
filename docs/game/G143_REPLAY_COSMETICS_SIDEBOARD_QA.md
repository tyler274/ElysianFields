# G143.29 Replay, Cosmetics/Playmats, and BO3 Sideboard QA

## Summary

Audited and added targeted regression suites across:

- `crates/ef-replay-match-theater` (`tests/g143_replay_theater_qa.rs`, 3 tests)
- `crates/ef-cosmetics-playmats` (`tests/g143_cosmetics_playmats_qa.rs`, 3 tests)
- `crates/ef-sideboard-bo3-ux` (`tests/g143_sideboard_bo3_qa.rs`, 3 tests)

Zero blocking production defects required modification in these three crates.

## Coverage Added

- **`ef-replay-match-theater`**: Book 1-4B spoiler scrubbing across plain, leetspeak, Cyrillic/Greek homoglyph, fullwidth, zero-width, and bidi-reversed tokens plus post-reveal pass-through and ASCII length truncation; `ReplayAnteIntegrityHeader` saturation and zero starter/design loss; `constant_time_eq_u64`/`constant_time_eq_bytes`; `PlaybackCursor` rejection paths; signed archive round-trip and tamper rejection; full `PerspectiveMode` exposure matrix and `CommanderReplayBookmarkBundle` canary isolation and digest determinism; `showcase_replay_match_theater()` determinism.
- **`ef-cosmetics-playmats`**: `compute_weather_playmat_spec` clamping across all 5 `PlaymatWeatherKind`s (`rain == 0 => wet_gloss == 0`, `reduced_motion` flash cap `REDUCED_MOTION_FLASH_CAP_BPS` and `#D8E2F0FF`); Commercial vs NonCommercial sleeve license gating across all 4 `IntaglioSleevePreset`s and narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e`; `BoardPetStateMachine::trigger_fidget` saturation near `u64::MAX`, timestamp regression, cooldown, and reduced-motion tag swap; `render_playmat_svg` reduced-motion `<animateTransform` suppression and zero external URLs.
- **`ef-sideboard-bo3-ux`**: all 10 `CompanionKind` checks plus mana symbol parsing; `Bo3MatchClock` overtime turns (`WinnerByGameScoreInOvertime`, `DrawByOvertimeTurns`), chess-clock expiry, concession, post-resolution rejection, and `AntiSlowPlayTracker` escalation/reset; `Bo3SideboardController` `swap_pair`, `reset_to_registered` + `undo`, illegal submit rejection, timer auto-submit revert to registered Game-1 decklist, and `showcase_sideboard_bo3_ux()` determinism.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-replay-match-theater -p ef-cosmetics-playmats -p ef-sideboard-bo3-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-replay-match-theater -p ef-cosmetics-playmats -p ef-sideboard-bo3-ux --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-replay-match-theater -p ef-cosmetics-playmats -p ef-sideboard-bo3-ux --lib --tests`: PASS (`154/154`)
  - `ef-cosmetics-playmats` (`49/49`): `lib` 0, `ascii_hud_snapshot_tests` 2, `bevy_plugin_tests` 0, `cosmetics_playmats_tests` 29, `entitlement_and_foil_budget_bounds_tests` 2, `g140_cosmetics_playmats_audit_tests` 2, `g140_cosmetics_playmats_qa_tests` 4, `g141_cosmetics_qa` 4, `g143_cosmetics_playmats_qa` 3, `weather_and_intaglio_showcase_tests` 3
  - `ef-replay-match-theater` (`55/55`): `lib` 1, `anti_tamper_and_privacy_guard_tests` 3, `commander_bookmarks_and_fow_tests` 2, `commander_gauntlet_replay_tests` 3, `g140_replay_match_theater_audit_tests` 3, `g140_replay_match_theater_qa_tests` 3, `g141_replay_theater_qa` 4, `g143_replay_theater_qa` 3, `qa_g66_tabletop_systems_gate` 4, `replay_scrub_and_fow_perspective_tests` 3, `replay_theater_tests` 26
  - `ef-sideboard-bo3-ux` (`50/50`): `lib` 0, `ascii_hud_snapshot_tests` 2, `bevy_plugin_tests` 0, `bo3_match_timer_and_swap_audit_tests` 2, `g140_sideboard_bo3_ux_audit_tests` 3, `g140_sideboard_bo3_ux_qa_tests` 4, `g141_sideboard_qa` 2, `g143_sideboard_bo3_qa` 3, `sideboard_bo3` 30, `tournament_clock_and_wishboard_tests` 4
- `python3 scripts/check_wall.py`: PASS (`3765 file(s) scanned, 0 violations`)
