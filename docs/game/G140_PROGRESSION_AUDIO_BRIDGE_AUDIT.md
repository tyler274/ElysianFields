# G140.291 Audit Report: `g124_progression_audio_bridge`

Pure-ASCII audit and hardening report for `crates/ef-arena-bevy-gui/src/g124_progression_audio_bridge.rs` covering pure-ASCII text, Commercial fallback narrator UUID gating (`00613a3b-6460-4b4c-81df-13b06418310e`), progression/audio bounds, non-finite weather clamping, and clean match restart resets.

## Scope

- Modified: `crates/ef-arena-bevy-gui/src/g124_progression_audio_bridge.rs`
- Added: `crates/ef-arena-bevy-gui/tests/g140_progression_audio_bridge_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **Pure-ASCII & Commercial voice fallback verification**:
   - `g124_progression_audio_bridge.rs` contains zero non-ASCII bytes.
   - Verified `G124_COMMERCIAL_FALLBACK_NARRATOR_UUID` equals `00613a3b-6460-4b4c-81df-13b06418310e` and gates both `weather_cues` and `lapidary_cues` when `DistributionProfile::Commercial` and `is_non_commercial_clone` are active.
2. **Non-finite weather & unbounded audio/distance inputs**:
   - Added `MAX_AUDIO_BPS` (`10_000`), `unit_float_to_bps(f32) -> u32` (maps `NaN` and infinities deterministically to `0`, clamps finite values to `[0.0, 1.0]`), `clamp_thunder_distance_m(u32) -> u32` (clamps to `MAX_THUNDER_DISTANCE_M`), and `clamp_audio_bps(u16) -> u16`.
   - Wired `unit_float_to_bps` into `sync_g124_cosmetics_and_haptics_system` for `rain_intensity` and `fog_density`, and clamped `weather_input.{rain_intensity_bps, fog_density_bps, flash_intensity_bps}` to `MAX_AUDIO_BPS`.
   - Wired `clamp_thunder_distance_m` and `clamp_audio_bps` into `trigger_thunder_event` and `trigger_lapidary_reveal`.
3. **Unbounded transient cue queues**:
   - Added `MAX_QUEUED_VOICE_CUES` (`128`) and drained oldest entries on overflow in `trigger_thunder_event` and `trigger_lapidary_reveal`.
4. **Clean match restart reset**:
   - Added `G124ProgressionAudioBridgeState::reset_for_match_restart(&mut self)` to clear `thunder_cue`, `lapidary_reveal_cue`, `last_cue_bundle`, `weather_cues`, `lapidary_cues`, and `voice_bundle`, reset `autopass_throttle`, refresh progression badges, recompute `snapshot_digest`, and leave `dirty = true`, while preserving persistent `lapidary_stash`, accessibility preferences, and licensing profile.

## Regression Coverage

`crates/ef-arena-bevy-gui/tests/g140_progression_audio_bridge_audit_tests.rs`:
1. `commercial_fallback_uuid_gates_both_thunder_and_lapidary_cues`
2. `audio_and_weather_bounds_reject_non_finite_and_clamp_extremes`
3. `voice_cue_queues_cap_at_max_and_retain_newest_entries`
4. `match_restart_reset_clears_transient_cues_and_preserves_persistent_vault`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_progression_audio_bridge_audit_tests --offline --locked`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g124_progression_audio_bridge_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
