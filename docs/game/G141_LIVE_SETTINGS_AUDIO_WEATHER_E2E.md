# G141 Live Settings, Audio/Haptics, and Weather E2E Verification

Wave G141.7 adds headless Bevy 0.20.1 end-to-end integration tests in
`crates/ef-arena-bevy-gui/tests/g141_live_settings_audio_weather_e2e.rs`
(`#![forbid(unsafe_code)]`) covering live zero-restart settings propagation,
spatial audio/haptics routing, weather speed-of-sound thunder delays, surface
wetness coupling, and modal parity bounds. No `Cargo.toml`, `Cargo.lock`, or
existing runtime files were modified.

## Verified Seams

1. **Live settings, VRAM clamping, and neural budget sync**
   (`live_settings_zero_restart_vram_clamping_and_neural_budget_sync`):
   - `G126LiveSettingsAutopassBridgePlugin` clamps `vram_budget_mib` to
     `G126_MIN_VRAM_BUDGET_MIB..=G126_MAX_VRAM_BUDGET_MIB`, truncates oversized
     `seat_snapshots` to `G126_MAX_SEAT_SNAPSHOTS`, and keeps
     `restarts_required == 0`.
   - `G127Dlss5NeuralGuiBridgePlugin` computes `estimated_vram_mib` via
     `compute_neural_vram_mib`, clamps `artist_style_lock_bps` to
     `DLSS5_MAX_STYLE_LOCK_BPS`, rejects `requested_spatial_radius_halving`
     (incrementing `halving_rejections` while keeping
     `spatial_radius_halving_allowed == false`), caps
     `temporal_flicker_sensitivity_bps` at
     `DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS` when `reduced_motion` flips on via
     `SettingsCommandEvent::ApplyImmediate`, and keeps `restarts_required == 0`.
   - `format_autopass_hud_badge` gives `Full Control / Manual` strict
     precedence over `Auto-Pass: ON`.

2. **Audio listening mode and reduced-motion propagation**
   (`live_settings_audio_listening_mode_and_reduced_motion_propagate_to_ecs`):
   - Switching `LiveSettingsRes` between `SpeakersStereo` (`reduced_motion = true`)
     and `HeadphonesBinaural` (`reduced_motion = false`) propagates cleanly to
     `LightningSystemState::motion_mode`, `SpatialListener::listening_mode`, and
     `G124ProgressionAudioBridgeState` (`spatial_profile` and
     `accessibility.{reduced_motion, reduced_haptics}`) with zero restarts.

3. **Audio/haptics bounds, queue cap, and commercial fallback gate**
   (`audio_haptics_thunder_bounds_queue_cap_and_commercial_gate`):
   - `unit_float_to_bps` maps `NaN`, `+inf`, `-inf`, and negative values to `0`,
     scales `0.5 -> 5000`, and clamps `2.5 -> MAX_AUDIO_BPS`.
   - `clamp_audio_bps` and `clamp_thunder_distance_m` clamp `u16::MAX`/`u32::MAX`
     to `MAX_AUDIO_BPS` and `SPATIAL_MAX_THUNDER_M`.
   - `G124ProgressionAudioBridgeState::trigger_thunder_event` sets
     `arrival_delay_ms == 1000` for `343 m`, routes non-commercial clones to
     `G124_COMMERCIAL_FALLBACK_NARRATOR_UUID` with
     `used_commercial_fallback == true`, caps `weather_cues` at
     `MAX_QUEUED_VOICE_CUES`, and preserves licensing settings across
     `reset_for_match_restart`.

4. **Weather speed-of-sound delay and surface wetness coupling**
   (`weather_thunder_speed_of_sound_delay_and_wetness_coupling_e2e`):
   - `PendingThunderQueue::schedule_thunder_from_bolt_world_pos` with
     `WeatherPreset::Thunderstorm` and manual `250 ms` ticks yields `0` cracks
     after `3` ticks (`0.75 s`), `1` crack on tick `4` (`1.00 s`, `343 m`) with
     `HudCompassArc` thunder indicator lit and `wetness_bps == 7500`
     (`rain_droplets == true`), still `1` crack through tick `7` (`1.75 s`), and
     `2` cracks on tick `8` (`2.00 s`, `686 m`).
   - Snapping `WeatherDirector` back to `WeatherPreset::Clear` transitions
     `weather_input.kind` to `PlaymatWeatherKind::ClearDay` and clears card
     wetness (`wetness_bps == 0`, `rain_droplets == false`).

5. **Modal parity delay, wetness, and chapter clamping**
   (`modal_parity_weather_delay_wetness_and_chapter_clamping`):
   - `thunder_delay_ms_pure` produces `0`, `247`, `1000`, `2000`, and `58309` ms
     for `0`, `85`, `343`, `686`, `MAX_THUNDER_DISTANCE_M`, and `u32::MAX`.
   - `DesktopModalParityState` clamps thunder distance to
     `MAX_THUNDER_DISTANCE_M`, sets `WeatherWetnessTier::Storm` and `343 m`
     (`1000 ms`) on `WeatherStrikeLightning`, and clamps `story_chapter` to
     `1..=6`.

6. **Auto-pass decision matrix and digest determinism**
   (`autopass_seat_evaluation_and_snapshot_digest_determinism`):
   - Covers `AutoPassPriority`, `HoldNotPrioritySeat`, `HoldDisabled`,
     `HoldFullControl`, `HoldStackInterrupt`, and `HoldHasLegalActions`.
   - Verifies `G126LiveSettingsAutopassState::recompute_digest` matches for
     identical commands and diverges when `raytraced_audio_enabled` flips.

## Noted Non-Blocking Architecture Observation

- Under default crate features, `ef-arena-bevy-gui` depends on
  `ef-tabletop-audio-haptics` without its `bevy-plugin` feature (enabled under
  the optional `audio-live` feature). Under default features,
  `G115UnifiedMountPlugin` drives `LiveSettingsBevyPlugin`,
  `LapidaryBevyUiPlugin`, `WeatherCorePlugin`, and `RaytracedAudioPlugin`
  directly, while `G124ProgressionAudioBridgePlugin` owns the audio/haptics
  state bridge.

## Offline Verification Results

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 -p ef-arena-bevy-gui --all-targets --offline --locked -- -D warnings`: PASS (0 warnings, 5.90s)
- `cargo test -j 2 -p ef-arena-bevy-gui --test g141_live_settings_audio_weather_e2e --offline --locked -- --nocapture`: PASS (`6 passed; 0 failed; 0 ignored; finished in 0.14s`)
- `python3 scripts/check_wall.py`: PASS (`3511 file(s) scanned, 0 violations`)
