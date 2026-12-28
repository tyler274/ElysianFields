# G141.54 Audio Director & Stem Mixer HUD QA

Crates:
- `crates/ef-audio-director` (`tests/g141_audio_director_qa.rs`)
- `crates/ef-stem-mixer-hud` (`tests/g141_stem_mixer_hud_qa.rs`)

## Verified Invariants

### `ef-audio-director`
1. **7-stem crossfades, ducking, and non-finite gain math (`adaptive_soundscape_and_thunder_cues.rs`, `mixer.rs`)**:
   - All 6 `SoundscapeGameState` targets lie within `0..=10_000` bps; `step_stem_gains_bps` clamps `u16::MAX` inputs and converges monotonically.
   - `db_to_linear` returns `0.0` for `NaN`, `+Inf`, `-Inf`, and overflowing positive dB values (`10_000.0`).
   - Voice cue ducking lowers `effective_music_gain_db()` below `0.0` and recovers cleanly to `0.0`.
   - `thunder_delay_ms_with_speed` rejects speeds outside `[300, 380]` m/s and distances `> MAX_THUNDER_DISTANCE_M`; `schedule_thunder_cue` saturates `u64::MAX` timestamps.
   - `hot_swap_spatial_mode` requires `0` restarts with `parity_ok == true`.
2. **Commercial narrator fallback UUID & spoiler firewall (`commercial_audio_and_spoiler_gate.rs`)**:
   - `CANONICAL_NARRATOR_FALLBACK_ID` equals `00613a3b-6460-4b4c-81df-13b06418310e`.
   - `Commercial` mode replaces `WikiClonedVoice`, `non_commercial_only`, empty, and malformed UUIDs with `CANONICAL_NARRATOR_FALLBACK_ID`.
   - Book 1-4B spoiler gate scrubs gated v4.x tokens (`concat!`) to `[REDACTED_AUDIO_CUE]` and unlocks at Book 5A (`5`).
   - `step_audio_director_showcase` is deterministic across repeated calls.

### `ef-stem-mixer-hud`
1. **Stem volume clamping & mute/solo matrix (`stem_volume_and_mute_mask_bounds.rs`)**:
   - `clamp_stem_volume_bps_pure` clamps to `[0, 10_000]` bps; `validate_stem_channel_index_pure` rejects `0` count, `> 16` count, and `idx >= count`.
   - Out-of-range channels evaluate to `0`; mute overrides solo; non-solo channels silence when any active solo bit is set; inactive high solo bits (`>= channel_count`) are masked off.
2. **Licensing gate & deterministic HUD digests (`licensing.rs`, `mixer.rs`)**:
   - `Commercial` routes `OggCloned` bindings to `CANONICAL_NARRATOR_FALLBACK_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`); `NonCommercial` retains original voice IDs.
   - `showcase_stem_mixer_hud` and `StemMixerHud::digest_hex` are deterministic and state-sensitive.

## Verification Results

- `cargo fmt -p ef-audio-director -p ef-stem-mixer-hud -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-audio-director -p ef-stem-mixer-hud --all-targets -- -D warnings`: PASS (0 warnings, 4.96s)
- `cargo test -j 2 --offline --locked -p ef-audio-director -p ef-stem-mixer-hud --lib --tests`: PASS (78/78: `ef-audio-director` 40/40, `ef-stem-mixer-hud` 38/38)
- `python3 scripts/check_wall.py`: PASS (3573 file(s) scanned, 0 violations)
