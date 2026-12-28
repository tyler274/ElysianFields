# G140 Audio Playback Bridge Audit

Hardening audit for `crates/ef-audio-playback-bridge/src/`:

## Findings & Fixes
1. **Unbounded mix duration / OOM guard (`mixer.rs`)**: Added `MAX_MIX_DURATION_MS = 300_000` (5 minutes) in `MixerRenderConfig::validate()` and switched frame calculations in `render_boss_phase_mix` to `usize::try_from(...)`.
2. **Non-finite `DialogueCueWindow` & PCM guards (`mixer.rs`)**: Rejected non-finite `stereo_pan` and non-finite/negative `fundamental_hz` in `MixerRenderConfig::validate()`, and mapped any non-finite limited sample to `0.0` in `render_boss_phase_mix` so `peak_amplitude`, `pcm_f32`, and `pcm_i16` stay strictly finite.
3. **WAV header integer overflow checks (`mixer.rs`)**: Switched `block_align` and `byte_rate` in `encode_wav_pcm_s16le` to `checked_mul` returning `Err(AudioPlaybackError::InvalidWav { .. })`.
4. **Pure-ASCII doc hygiene (`mixer.rs`)**: Replaced `U+2248` glyphs in doc comments with ASCII `~`.
5. **Regression tests (`tests/g140_audio_playback_bridge_audit_tests.rs`)**: 3 tests covering excess mix duration, non-finite cue parameters, WAV `block_align`/`byte_rate` overflow, `equal_power_crossfade_gains(NaN)`, and `Commercial` canonical narrator UUID fallback.
