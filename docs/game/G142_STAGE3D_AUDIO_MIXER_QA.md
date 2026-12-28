# G142 Stage3D Firewall and Audio Mixer Bounds QA

## Scope

Branch: `feat/g142-stage3d-audio-mixer-qa` (base `a48193a7`).
Crates verified: `ef-stage3d-core` and `ef-audio-playback-bridge`.
No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Deliverables

1. `crates/ef-stage3d-core/tests/g142_stage3d_firewall_qa.rs` (`#![forbid(unsafe_code)]`, 8 tests):
   - Early-volume Spoiler Firewall coverage across `book-01`, `book-02`, `book-03`, `book-04a`, `book-04b`, trimmed/uppercased variants, `n1-*` through `n4-*`, and `nc*`.
   - Case and invisible format-character obfuscation checks (`U+00AD`, `U+200B`, `U+200C`, `U+200F`, `U+202A`, `U+202E`, `U+2066`, `U+2069`, `U+FEFF`) across all 10 checked text fields (`act_title`, `book_title`, `narrator_persona`, scene `title`/`location`, beat `text`/`qwen_performance_text`/`omnivoice_performance_text`/`qwen_instruct`, and `sound_events[*].detail`).
   - Late-volume unlock checks (`book-05a`, `book-05b`, `BOOK-05A`, `n5-1`).
   - Schema version, duplicate cast/scene IDs, unknown foreign keys, `Commercial` license gate, unsafe asset paths (empty, NUL, control chars, backslash, absolute, URI scheme, Windows drive prefix, percent-encoded traversal, `..`), `stereo_pan` / `intensity` / `blendshape_hint` bounds.
   - Monotonic `StageCueWindow` validation (`u64::MAX`, equal start, inverted, regressed) and `StemPolyphonyState` clamping/acquire/release fail-closed checks.
   - Deterministic `map_beat_to_vrm_pose` and serde JSON round-trip digest checks, including extreme and non-finite inputs.

2. `crates/ef-audio-playback-bridge/tests/g142_audio_mixer_bounds_qa.rs` (`#![forbid(unsafe_code)]`, 7 tests):
   - Lossless `encode_wav_pcm_s16le` round-trip over `[i16::MIN, -32767, -1, 0, 1, 32767, i16::MAX, -16384]`, empty 44-byte header, and error checks on zero sample rate, zero channels, unaligned sample count, `block_align` overflow, and `byte_rate` overflow.
   - `parse_and_verify_wav_header` rejection of short/truncated buffers, bad `RIFF`/`WAVE`/`fmt `/`data` signatures, `fmt_size != 16`, non-PCM format tags, mismatched `data_bytes`, and mismatched `riff_size`.
   - `soft_knee_limit` and `equal_power_crossfade_gains` non-finite sanitization (`NaN`, `+Inf`, `-Inf`), unit-power conservation, and peak bounding in `[-0.98, 0.98]` / `[0.0, 1.0]`.
   - `MixerRenderConfig::validate()` rejection of out-of-range sample rates, zero/oversized durations, invalid transition offsets, zero crossfade durations, positive/non-finite ducking dB, non-finite `stereo_pan`, and negative/non-finite `fundamental_hz`.
   - Deterministic `render_boss_phase_mix` output (`wav_bytes` and `wav_fnv1a_checksum` parity, `clipped_samples == 0`, `nan_or_inf_samples == 0`, valid 44-byte WAV header, equal-power sum near `1.0`), plus extreme pan/duck clamping.
   - `enforce_voice_gate` enforcement of the canonical Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`, empty-prompt/wrong-UUID/empty-UUID fail-closed blocking, and zero leakage of local cloned asset paths.
   - `playback_bus_and_ducking_bounds` checks for gain clamping, mute override precedence, ducking floor clamping, selective bus ducking (`Music` and `Ambience` only), and `PlaybackBusPoolState` cap/conservation invariants.

## Bug Fixed

- `crates/ef-audio-playback-bridge/src/mixer.rs` (`equal_power_crossfade_gains`): `f32::cos(FRAC_PI_2)` returned a tiny negative value (`-4.371139e-8`) at `t = 1.0`, violating the `[0.0, 1.0]` gain range. Clamped both returned gains with `.clamp(0.0, 1.0)`, matching `ef_core::pcm::constant_power_pan_gains`.

## G142.37 Hardening (`feat/g142-stage3d-wav-harden`, base `d5df4835`)

1. `crates/ef-stage3d-core/src/validate.rs` (`check_spoiler_firewall` / `check_text_field`):
   - Extended early-volume Spoiler Firewall coverage to `scenes[*].pov` and `sound_events[*].track_id` (12 total checked fields).
   - Added RTL bidi control detection (`U+202B`, `U+202E`, `U+2067`) checking reversed normalized substrings in addition to forward stripped substrings while keeping Book 5A+ (`book-05a`, `book-05b`, `n5-1`) unlocked.
   - Added `firewall_blocks_rlo_reversed_and_metadata_tokens_early_and_unlocks_book_5a` in `crates/ef-stage3d-core/tests/g142_stage3d_firewall_qa.rs` (now 9 tests).
2. `crates/ef-audio-playback-bridge/src/mixer.rs` (`parse_and_verify_wav_header`):
   - Hardened canonical RIFF/WAV header validation to reject `channels == 0` and `sample_rate_hz == 0` with `AudioPlaybackError::InvalidWav`.
   - Added zero-channel and zero-sample-rate regression assertions in `crates/ef-audio-playback-bridge/tests/g142_audio_mixer_bounds_qa.rs` (7 tests).

## Remaining Non-Blocking Notes

- `ef-stage3d-core::check_spoiler_firewall` does not fold leetspeak, homoglyphs, or combining marks (the full normalized sliding-window scanner lives in `ef-hsrmd-stage-compiler::spoiler`).

## Verification (G142.37)

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-stage3d-core -p ef-audio-playback-bridge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-stage3d-core -p ef-audio-playback-bridge --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-stage3d-core -p ef-audio-playback-bridge --lib --tests`: PASS (`85/85`)
  - `ef-audio-playback-bridge`: `58/58` (`lib` 5, `bevy_plugin_tests` 0, `g140_audio_playback_bridge_audit_tests` 3, `g140_audio_playback_bridge_qa_tests` 4, `g142_audio_mixer_bounds_qa` 7, `kinetic_sfx_tests` 7, `playback_bridge_tests` 21, `playback_bus_and_ducking_bounds_tests` 2, `weather_audio_tests` 9)
  - `ef-stage3d-core`: `27/27` (`lib` 0, `g140_stage3d_core_audit_tests` 2, `g140_stage3d_core_qa_tests` 4, `g141_stage3d_qa` 2, `g142_stage3d_firewall_qa` 9, `stage3d_validation` 8, `stage_timeline_and_stem_bounds_tests` 2)
- `python3 scripts/check_wall.py`: PASS (`3689 file(s) scanned, 0 violations`)
