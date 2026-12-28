# G141 Playable Slice and Playable Shell QA

Wave G141.63 adds targeted QA suites in
`crates/ef-arena-playable-slice/tests/g141_playable_slice_qa.rs` and
`crates/ef-playable-shell/tests/g141_playable_shell_qa.rs`
(`#![forbid(unsafe_code)]`) covering save profile integrity, legal-action and
bounds safety, replay determinism, 0 ms instant-skip parity, and malformed
input guards. No `Cargo.toml`, `Cargo.lock`, or runtime files were modified.

## Verified Invariants

### `ef-arena-playable-slice` (`4` new tests, `33/33` total)

1. `table_frame_token_cap_boundaries_and_extreme_match_indices`:
   - `token_count == 1` and exact `MAX_PLAYABLE_FRAME_TOKENS` conserve exact
     token totals across clusters (`hand_fan.slots == 3`,
     `phase_strip.steps == 12`).
   - `0`, `MAX_PLAYABLE_FRAME_TOKENS + 1`, and `u32::MAX` fail closed with
     `PlayableSliceError::InvalidConfig`.
   - `match_index == 0` and `u32::MAX` complete cleanly with saturating ID
     arithmetic.
2. `slice_bounds_edge_cases_and_clamp_idempotence`:
   - `clamp_slice_turn_cap_pure`, `clamp_life_total_pure`, and
     `clamp_hand_size_pure` are idempotent across `0`, boundary, and
     `MIN`/`MAX` extremes.
   - `validate_slice_turn_pure`, `validate_legal_action_index_pure`, and
     `validate_hand_size_pure` fail closed on empty menus, zero caps, and
     out-of-range indices.
   - `apply_life_delta_clamped_pure` saturates cleanly at `MIN_SLICE_LIFE` and
     `MAX_SLICE_LIFE`.
3. `replay_determinism_player_name_sensitivity_and_ascii_showcase_json`:
   - `run_playable_arena_session` is bit-for-bit identical for repeated runs
     and diverges when `player_name` changes under the same seed.
   - `run_playable_arena_slice_showcase_json` emits deterministic pure-ASCII
     JSON that decodes identically to `run_playable_arena_slice_showcase`.
4. `schedule_audit_and_swarm_clarity_conservation_invariants`:
   - `build_playable_slice_schedule` (`15` systems) has zero concurrent and
     zero residual conflicts; `build_unsynced_slice_hazard_probe` catches
     `ConflictKind::ResidualDirtyRead` and auto-repairs.
   - `run_bevy_wave_execution_check` verifies `ApplyDeferred` barrier visibility
     for `1` spawned entity.
   - `run_swarm_clarity_bridge` conserves `SWARM_TOKEN_COUNT` (`1000`) with
     `leaked_bytes == 0`, host CPU overhead under `5%`, and all `5` WCAG
     color-vision profiles passing.

### `ef-playable-shell` (`5` new tests, `34/34` total)

1. `save_profile_control_chars_length_limit_and_malformed_json_guards`:
   - Accepts exact `128`-byte `player_id` and rejects `129` bytes and control
     characters (`\0`, `\n`, `\r`, `\t`).
   - Rejects empty, truncated, `null`, array, and invalid UTF-8 payloads with
     `ShellError::SaveSerialization`.
   - Rejects exact `MAX_SAVE_PAYLOAD_BYTES + 1` with
     `ShellError::SavePayloadTooLarge`.
2. `save_slot_store_preserves_good_backup_across_corrupt_primary_commit`:
   - After committing v1 and v2 (backup = v1, primary = v2), corrupting
     primary and committing v3 leaves the verified v1 backup untouched (never
     overwriting backup with corrupt bytes).
   - Corrupting primary or starting from an empty primary slot recovers v1
     atomically and marks `primary_repaired == true`.
3. `tampered_save_fields_fail_checksum_and_volume_bitset_is_idempotent`:
   - Mutating `unlocked_decks`, `campaign_clear_bitset`, `revision`, or
     `distribution_mode` without resealing fails with
     `ShellError::SaveChecksumMismatch`.
   - `mark_volume_cleared` is idempotent and `is_volume_cleared` returns
     `false` for `CAMPAIGN_VOLUME_COUNT` and `u8::MAX`.
4. `zero_ms_skip_parity_all_four_device_families_and_touch_gestures`:
   - Keyboard, Gamepad, Touch, and Assist/WCAG all emit
     `ShellCommand::SkipInstant { latency_ms: 0 }`, clear `cutscene_active`,
     and pass `audit_instant_skip_guarantee`.
   - Removing `RawKey::KeyS` breaks the audit; all three remap APIs reject
     `1 ms` and `u64::MAX` skip latencies.
   - All `TouchGesture` variants map deterministically; shell skip stamps
     `profile.tutorial.instant_skip_verified = true`.
5. `streaming_budget_oversized_tile_mode_determinism_and_history_cap`:
   - Single tiles exceeding `MobileWebGpu` per-frame budget are rejected in
     `oversized_rejected` while valid tiles upload with exact conservation.
   - Identical seeds produce identical `RoguelikeEndgame` and `PvpveBetrayal`
     receipts (`economy_conserved == true`, `player_count == 4`).
   - `TheaterArchive` rejects mismatched acts and future-book replays behind
     the Spoiler Firewall; `launched_history` is capped at `256` entries.

## Noted Non-Blocking Observations

- Neither `ef-arena-playable-slice` nor `ef-playable-shell` depends on
  `ef-core`, so each retains its own small local FNV-1a 64-bit helper
  (`fnv1a_update` / `fnv1a_64_update`).
- `SaveProfileV1::validate_fields` checks `char::is_control` and byte length
  `<= 128` for `player_id`; non-control Unicode characters (such as formatting
  or BiDi marks) are not separately filtered.
- `ShellQualityTier::estimated_vram_mib` carries its own static MiB lookup
  table (`992`, `1848`, `3278`, `7291`, `13006`), separate from the estimator
  tables in `ef-live-settings` and `ef-crossplatform-perf-hud`.

## Offline Verification Results

- `cargo fmt -p ef-arena-playable-slice -p ef-playable-shell -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-playable-slice -p ef-playable-shell --all-targets -- -D warnings`: PASS (0 warnings, 0.67s on final incremental run)
- `cargo test -j 2 --offline --locked -p ef-arena-playable-slice -p ef-playable-shell --lib --tests`: PASS (`67/67`: `ef-arena-playable-slice` `33/33` [lib 20, `bevy_plugin_tests` 0, `g140_arena_playable_slice_audit_tests` 3, `g140_arena_playable_slice_qa_tests` 4, `g141_playable_slice_qa` 4, `slice_turn_and_legal_action_bounds_tests` 2]; `ef-playable-shell` `34/34` [lib 21, `g140_playable_shell_audit_tests` 3, `g140_playable_shell_qa_tests` 3, `g141_playable_shell_qa` 5, `live_settings_and_a11y_routing_tests` 2])
- `python3 scripts/check_wall.py`: PASS (`3584 file(s) scanned, 0 violations`)
