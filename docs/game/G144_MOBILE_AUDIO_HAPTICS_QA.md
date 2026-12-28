# G144.6 Mobile TLS, Audio Mixer, and Haptics QA

## Scope

Branch: `feat/g144-mobile-audio-haptics-qa` (base `0b5d0b48`).
Target crates audited:
- `crates/ef-mobile-desktop`
- `crates/ef-audio-playback-bridge`
- `crates/ef-tabletop-audio-haptics`

Production fix in `crates/ef-mobile-desktop/src/config.rs::parse_server_addr` (no `Cargo.toml`, `Cargo.lock`, or rules files were modified).

## Audit Findings

- **`ef-mobile-desktop` (1 real bug fixed)**: `parse_server_addr` previously ran `raw.trim()` before checking `is_control()`, allowing leading/trailing control characters such as `"http://127.0.0.1:8089\n"` to pass silently. Fixed by rejecting `raw.chars().any(char::is_control)` prior to trimming, then checking `trimmed.chars().any(char::is_whitespace)`. Confirmed `https://` (case-insensitive), `wss://`, empty strings, whitespace, and control chars all fail closed with zero plain-TCP downgrade.
- `ef-audio-playback-bridge`: `equal_power_crossfade_gains` clamps `.cos()`/`.sin()` strictly into `[0.0, 1.0]` with zero overshoot and sanitizes non-finite inputs; `parse_and_verify_wav_header` rejects zero channels, zero sample rate, non-PCM format tags, RIFF/data size mismatches, truncation, and bad magic; `apply_ducking_and_mute_pure`, `compute_bus_effective_gain_bps`, and `PlaybackBusPoolState` enforce mute precedence, monotonic ducking, and conserved channel pools (`<= 64`).
- `ef-tabletop-audio-haptics`: `compute_haptic_pulse` and `clamp_haptic_pulse_pure` enforce mute, zero-intensity, `REDUCED_HAPTICS_CEILING_BPS` (`4_000`), and `MAX_HAPTIC_DURATION_MS` (`500`); `try_emit_haptic_pulse_pure` enforces cooldown (`40..=5_000` ms) and clock-rollback fail-closed suppression; `allocate_sfx_voice_pure` enforces cap (`1..=32`), expiry reuse, and strict priority stealing.

## Added QA Suites

1. `crates/ef-mobile-desktop/tests/g144_mobile_tls_guard_qa.rs` (3 tests)
2. `crates/ef-audio-playback-bridge/tests/g144_audio_mixer_harden_qa.rs` (3 tests)
3. `crates/ef-tabletop-audio-haptics/tests/g144_haptics_polyphony_qa.rs` (3 tests)

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-mobile-desktop -p ef-audio-playback-bridge -p ef-tabletop-audio-haptics -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-mobile-desktop -p ef-audio-playback-bridge -p ef-tabletop-audio-haptics --all-targets -- -D warnings`: PASS (0 warnings, `2.23s`)
- `cargo test -j 2 --offline --locked -p ef-mobile-desktop -p ef-audio-playback-bridge -p ef-tabletop-audio-haptics --lib --tests`: PASS (`140/140`)
  - `ef-audio-playback-bridge`: `61/61` (lib 5, `bevy_plugin_tests` 0, `g140_audio_playback_bridge_audit_tests` 3, `g140_audio_playback_bridge_qa_tests` 4, `g142_audio_mixer_bounds_qa` 7, `g144_audio_mixer_harden_qa` 3, `kinetic_sfx_tests` 7, `playback_bridge_tests` 21, `playback_bus_and_ducking_bounds_tests` 2, `weather_audio_tests` 9)
  - `ef-mobile-desktop`: `32/32` (lib 0, bin 0, `g140_mobile_desktop_audit_tests` 4, `g141_mobile_desktop_qa` 4, `g142_mobile_tls_guard_qa` 3, `g144_mobile_tls_guard_qa` 3, `health_trends_records` 5, `live_mobile_worker_e2e` 4, `mobile_desktop_e2e` 9)
  - `ef-tabletop-audio-haptics`: `47/47` (lib 0, `bevy_plugin_tests` 0, `director_tests` 28, `g140_tabletop_audio_haptics_audit_tests` 1, `g140_tabletop_audio_haptics_qa_tests` 4, `g141_haptics_qa` 3, `g143_tabletop_haptics_qa` 2, `g144_haptics_polyphony_qa` 3, `haptic_pulse_and_sfx_polyphony_bounds_tests` 2, `weather_lapidary_spatial_cues_tests` 4)
- `python3 scripts/check_wall.py`: PASS (`3868 file(s) scanned, 0 violations`)
- Clean-room scan: `CLEAN_ROOM_PASS: 5 files, 0 issues`
