# G144.17 Raytraced Audio, Spatial Director, and Audio Director Audit

## Scope

Branch: `feat/g144-raytraced-audio-audit` (base `9839e70d`).
Target crates audited:
- `crates/bevy-raytraced-audio`
- `crates/ef-raytraced-audio-bevy`
- `crates/ef-spatial-audio-director`
- `crates/ef-audio-director`

No `Cargo.toml`, `Cargo.lock`, production code, or rules files were modified.

## Audit Findings

Zero blocking production defects were found across the four audited crates:
- `bevy-raytraced-audio`: propagation delay (`343 m/s`), clamped `1/r` distance gain, air absorption, radial Doppler (`[0.5, 2.0]`), Eyring/Sabine RT60 (`[0.05, 12.0]` s), muffling cutoff (`[180, 20_000]` Hz), and `outdoor_factor` sanitize non-finite inputs cleanly; config validation and integer energy-split checks fail closed.
- `ef-raytraced-audio-bevy`: `PendingThunderQueue` triggers visual flashes immediately, enforces `distance_m / 343.0` delay, softens cutoff under `reduced_motion`, and ignores non-finite/negative `dt_s`; weather coupling and bounce/absorption bounds remain finite and monotonic.
- `ef-spatial-audio-director`: stereo/VBAP 5.1/ITD/air helpers sanitize non-finite inputs with `LFE == 0.0` for point sources and strict Doppler-free stability (`1.0`); emitter pool, basis-point gain, and `u128`-safe `343 m/s` thunder-delay helpers fail closed.
- `ef-audio-director`: `db_to_linear` and `MixerState` reject non-finite gains, self-ducking rules, and positive attenuation; overlapping `Voice` + `SfxMythic` triggers apply the strongest attenuation once without double-ducking.

## Added QA Suites

1. `crates/bevy-raytraced-audio/tests/g144_raytraced_audio_audit_qa.rs` (2 tests)
2. `crates/ef-raytraced-audio-bevy/tests/g144_raytraced_audio_bevy_audit_qa.rs` (2 tests)
3. `crates/ef-spatial-audio-director/tests/g144_spatial_audio_audit_qa.rs` (2 tests)
4. `crates/ef-audio-director/tests/g144_audio_director_audit_qa.rs` (1 test)

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p bevy-raytraced-audio -p ef-raytraced-audio-bevy -p ef-spatial-audio-director -p ef-audio-director -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p bevy-raytraced-audio -p ef-raytraced-audio-bevy -p ef-spatial-audio-director -p ef-audio-director --all-targets -- -D warnings`: PASS (0 warnings, `0.45s`)
- `cargo test -j 2 --offline --locked -p bevy-raytraced-audio -p ef-raytraced-audio-bevy -p ef-spatial-audio-director -p ef-audio-director --lib --tests`: PASS (`139/139`)
  - `bevy-raytraced-audio`: `31/31` (lib 0, `g140_bevy_raytraced_audio_audit_tests` 6, `g140_bevy_raytraced_audio_qa_tests` 3, `g141_raytraced_spatial_audio_qa` 4, `g142_raytraced_audio_qa` 3, `g143_raytraced_audio_qa` 3, `g144_raytraced_audio_audit_qa` 2, `raytraced_audio_tests` 8, `spatial_binaural_room_bounds_tests` 2)
  - `ef-audio-director`: `44/44` (lib 0, `adaptive_soundscape_and_thunder_cues_tests` 3, `audio_director_tests` 20, `bevy_plugin_tests` 0, `commercial_audio_and_spoiler_gate_tests` 3, `g140_audio_director_audit_tests` 4, `g140_audio_director_qa_tests` 4, `g141_audio_director_qa` 2, `g143_audio_directors_qa` 3, `g144_audio_director_audit_qa` 1, `weather_stem_and_hrtf_tests` 4)
  - `ef-raytraced-audio-bevy`: `23/23` (lib 0, `g140_raytraced_audio_bevy_audit_tests` 3, `g140_raytraced_audio_bevy_qa_tests` 3, `g141_rt_audio_bevy_qa` 4, `g143_raytraced_audio_qa` 3, `g144_raytraced_audio_bevy_audit_qa` 2, `ray_bounce_and_absorption_bounds_tests` 2, `raytraced_audio_bevy_tests` 6)
  - `ef-spatial-audio-director`: `41/41` (lib 0, `bevy_plugin_tests` 0, `emitter_and_thunder_delay_bounds_tests` 2, `g140_raytraced_audio_thunder_qa_tests` 3, `g140_spatial_audio_director_audit_tests` 2, `g141_spatial_audio_qa` 4, `g142_spatial_director_qa` 5, `g143_spatial_directors_qa` 3, `g144_spatial_audio_audit_qa` 2, `spatial_audio_tests` 20)
- `python3 scripts/check_wall.py`: PASS (`3897 file(s) scanned, 0 violations`)
- Clean-room scan: `CLEAN_ROOM_PASS: 5 files, 0 issues`
