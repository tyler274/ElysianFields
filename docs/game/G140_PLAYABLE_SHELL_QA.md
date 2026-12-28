# G140.162 QA: `ef-playable-shell`

Clean-room integration QA suite verifying playable shell startup defaults,
6-mode route transitions, invalid command and save-profile rejections, and
deterministic showcase and live-settings digests.

## Test File

- `crates/ef-playable-shell/tests/g140_playable_shell_qa_tests.rs`

## Coverage

1. `startup_defaults_mode_index_mapping_and_full_route_transitions`: verifies
   `PlayableShell::new` startup defaults, `LaunchModeId` index round-trips and
   pure-ASCII labels, `Title` back safety, bidirectional wrap-around focus
   navigation, `OpenPause` toggling, no-op `Confirm` in `ActiveMode`,
   `ModeSelect` launch flow, and `ArchiveReplay` return routing.
2. `invalid_commands_validation_guards_and_save_profile_rejections`: verifies
   non-zero `SkipInstant` latency rejection in both `PlayableShell` and
   `InputRouter` without clearing `cutscene_active`, blank `player_id` and
   out-of-mask `campaign_clear_bitset` rejection, audio volume (`<= 100`) and
   subtitle scale (`75..=200`) bounds, `save_atomic` revision rollback on
   validation failure, empty-store `SaveUnrecoverable` handling, upper Commander
   bracket rejection, and unknown Theater Archive volume errors (all pure ASCII).
3. `deterministic_showcase_digest_and_live_settings_boundaries`: verifies
   byte-identical pure-ASCII JSON and FNV-1a digests from
   `run_playable_shell_showcase()`, exact `classify_vram_budget` threshold edges
   (`0`, `80%`, `80.1%`, `100%`, `>100%`), `effective_transition_ms` clamping at
   `u32::MAX`, and zero-restart `apply_live_settings_hotswap` digest sensitivity.
