# G142 Voice Cast Commercial and Spatial Audio Director QA

## Scope

Branch: `feat/g142-voice-cast-spatial-qa` (base `461e4848`).
Crates verified: `ef-voice-cast-bridge` and `ef-spatial-audio-director`.
No `Cargo.toml`, `Cargo.lock`, production, or rules files were modified.

## Deliverables

1. `crates/ef-voice-cast-bridge/tests/g142_voice_cast_commercial_qa.rs` (`#![forbid(unsafe_code)]`, 5 tests):
   - Canonical manifest verification under `DistributionProfile::NonCommercial` vs `DistributionProfile::Commercial`, asserting every cloned speaker reroutes to `DEFAULT_FALLBACK_NARRATOR_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`) with cleared `offline_asset_path` and non-empty `omnivoice_design_prompt`, while `narrator` stays `NativeNarrator`.
   - Case-insensitive `.ogg` cloned voice detection (`evaluate_cast_gate_pure` and `resolve_commercial_cast_member`), deterministic 16-hex `resolution_digest_hex`, and default prompt/UUID substitution.
   - `audit_cast_entry_commercial_and_spoiler` / `audit_cast_batch` fail-closed checks: exact `8-4-4-4-12` UUID validation, printable ASCII `8..=512`-byte `design_prompt` bounds, Commercial non-canonical fallback UUID rejection, Book 1-4B subtitle Spoiler Firewall (including RLO-reversed token redaction), and Book 5A unlock.
   - Offline manifest fail-closed checks: missing speaker, forbidden network URL schemes (`http://`, `https://`, `ftp://`, `file://`, `ws://`, `data:`), unsafe paths (empty, NUL, control chars, backslash, absolute POSIX, Windows drive letter, `..`), missing offline asset path, blank design prompt, and empty profile + manifest fallback UUID.
   - Deterministic, monotonic `resolve_voice_cast_cue_showcase()` report verification.

2. `crates/ef-spatial-audio-director/tests/g142_spatial_director_qa.rs` (`#![forbid(unsafe_code)]`, 5 tests):
   - Stereo equal-power panning and 2D pairwise VBAP 5.1 surround energy conservation, mirror symmetry, zero point-source LFE, Woodworth spherical-head ITD odd-symmetry and `MAX_ITD_SECONDS` ceiling, non-finite angle sanitization, and non-diegetic narrator invariance.
   - `AttenuationModel` and `compute_air_absorption_gain` monotonicity and non-finite/negative distance clamping, plus integer `thunder_delay_ms_checked` / `thunder_delay_ms_clamped` bounds (`343 m -> 1000 ms`, `686 m -> 2000 ms`, `50_000 m` ceiling, `u64::MAX` saturation).
   - Fail-closed listener (NaN, zero forward/up, collinear), source (NaN, Inf, overflowing distance), zero sample rate, attenuation config, and `peak_limit` non-finite / ceiling guards, plus Doppler-free invariant (`doppler_shift_ratio == 1.0`).
   - `ActiveEmitterPoolState` and basis-point attenuation gain clamping (`clamp_max_active_emitters`, `clamp_active_emitters`, `validate_attenuation_gain_bps`, `scale_gain_by_attenuation_bps`, acquire/release fail-closed checks).
   - `SpatialMixerConfig::validate()` guards (`MAX_MIX_DURATION_MS`, `limiter_ceiling >= 1.0`, NaN cue position) and deterministic Commercial `render_spatial_mix` parity (`stereo_wav_fnv1a_checksum`, `surround_fnv1a_checksum`, zero clipped/non-finite samples, zero Doppler deviation, and canonical narrator fallback enforcement).

## Non-Blocking Observations

- `ef-voice-cast-bridge::manifest::validate_offline_asset_path` does not check percent-encoded traversal sequences (`%2e`, `%2f`, `%5c`), unlike `ef-stage3d-core`.
- `ef-voice-cast-bridge::manifest::resolve_voice_cue` trusts a non-empty custom `profile.fallback_narrator_id` without checking equality against `DEFAULT_FALLBACK_NARRATOR_ID` (the strict equality check is enforced by `audit_cast_entry_commercial_and_spoiler` and `ef-audio-playback-bridge::enforce_voice_gate`).

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-voice-cast-bridge -p ef-spatial-audio-director -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-voice-cast-bridge -p ef-spatial-audio-director --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-voice-cast-bridge -p ef-spatial-audio-director --lib --tests`: PASS (`70/70`)
  - `ef-spatial-audio-director`: `36/36` (`lib` 0, `bevy_plugin_tests` 0, `emitter_and_thunder_delay_bounds_tests` 2, `g140_raytraced_audio_thunder_qa_tests` 3, `g140_spatial_audio_director_audit_tests` 2, `g141_spatial_audio_qa` 4, `g142_spatial_director_qa` 5, `spatial_audio_tests` 20)
  - `ef-voice-cast-bridge`: `34/34` (`lib` 0, `bevy_plugin_tests` 0, `commercial_cast_fallback_tests` 2, `commercial_fallback_and_spoiler_audit_tests` 2, `g140_voice_cast_bridge_audit_tests` 3, `g140_voice_cast_bridge_qa_tests` 3, `g141_voice_cast_qa` 3, `g142_voice_cast_commercial_qa` 5, `voice_bridge` 16)
- `python3 scripts/check_wall.py`: PASS (`3697 file(s) scanned, 0 violations`)
