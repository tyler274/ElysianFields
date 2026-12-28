# G141 Tabletop Audio Haptics & Voice Cast Bridge QA (`DAB-2953`)

Pure-offline QA verification for `crates/ef-tabletop-audio-haptics` and
`crates/ef-voice-cast-bridge` (test + doc only; zero runtime or `Cargo.*`
edits).

## Test Coverage Added

- `crates/ef-tabletop-audio-haptics/tests/g141_haptics_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `compute_haptic_pulse_duration_overflow_and_clamped_ceiling_behavior`: hover/flick and zero-intensity suppression; lethal trample `CombatImpact` (`500 ms` clamped directly to `MAX_HAPTIC_DURATION_MS`), `reduced_haptics` ceiling enforcement (`<= 4_000` bps, `15..=500 ms`), and phase-4+ `BossPhaseTransition` (`500 ms` clamped directly to `MAX_HAPTIC_DURATION_MS`).
  - `sfx_pool_tie_break_evicts_oldest_expiry_and_director_rejects_bad_json`: equal-priority eviction tie-break picks the earliest expiry slot, far-future `now_ms = u64::MAX - 5` with `duration_ms = u32::MAX` expires prior voices and saturates `ends_ms` at `u64::MAX`, and `from_json` rejects oversized and malformed JSON.
  - `director_ducking_recovery_ost_crossfade_and_digest_sensitivity`: OST crossfade midpoint (`5_000` bps) and completion (`10_000` bps), BGM duck hold/release recovery to `10_000` bps, rolling FNV-1a digest sensitivity, and pure-ASCII deterministic showcase JSON.
- `crates/ef-voice-cast-bridge/tests/g141_voice_cast_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
  - `offline_manifest_blocks_network_schemes_traversal_and_missing_fallback`: rejects `https://`, `http://`, `file://`, `ws://`, `data:`, `..`, absolute paths, Windows drive paths, backslashes, NUL bytes, whitespace paths, missing offline asset path for cloned voices, and blank OmniVoice `design_prompt` under `Commercial`.
  - `commercial_gate_blocks_unbacked_ogg_clones_and_validates_design_prompt_ascii`: enforces `validate_design_prompt` length and printable-ASCII bounds (rejects non-ASCII em dash and newline), rejects malformed fallback UUID, forces `.OGG` (case-insensitive) sources to `non_commercial_only = true` with fallback to `00613a3b-6460-4b4c-81df-13b06418310e`, and checks digest divergence between `Commercial` and `NonCommercial`.
  - `canonical_manifest_commercial_resolutions_clear_offline_asset_paths`: verifies every cloned canonical speaker clears `offline_asset_path` to `None`, sets `fallback_applied = true`, keeps `omnivoice_design_prompt`, and resolves to `DEFAULT_FALLBACK_NARRATOR_ID`.

## Real Non-Blocking Findings

1. **Resolved -- Raw Haptic Duration Clamped to `MAX_HAPTIC_DURATION_MS`**: `crates/ef-tabletop-audio-haptics/src/haptics.rs::compute_haptic_pulse` now clamps `duration_ms` to `MAX_HAPTIC_DURATION_MS` (`500 ms`), aligning raw output directly with `clamp_haptic_pulse_pure`.
2. **DRY / Policy Consistency Notes in `ef-voice-cast-bridge`**: `commercial_cast_fallback.rs` (`cast_gate_checksum_64`) and `commercial_fallback_and_spoiler_audit.rs` (`mix_audit_word`) define separate local 64-bit hash helpers. Also, `resolve_voice_cue` allows a custom non-empty `fallback_narrator_id`, whereas `audit_cast_entry_commercial_and_spoiler` strictly requires `DEFAULT_FALLBACK_NARRATOR_ID` (case-insensitive).

## Verified Offline Gates

- `cargo fmt -p ef-tabletop-audio-haptics -p ef-voice-cast-bridge -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-tabletop-audio-haptics -p ef-voice-cast-bridge --all-targets -- -D warnings`: PASS (0 warnings, 0.48s)
- `cargo test -j 2 --offline --locked -p ef-tabletop-audio-haptics -p ef-voice-cast-bridge --lib --tests`: PASS (`71/71`)
  - `ef-tabletop-audio-haptics`: `42/42` (`lib` 0, `bevy_plugin_tests` 0, `director_tests` 28, `g140_tabletop_audio_haptics_audit_tests` 1, `g140_tabletop_audio_haptics_qa_tests` 4, `g141_haptics_qa` 3, `haptic_pulse_and_sfx_polyphony_bounds_tests` 2, `weather_lapidary_spatial_cues_tests` 4)
  - `ef-voice-cast-bridge`: `29/29` (`lib` 0, `bevy_plugin_tests` 0, `commercial_cast_fallback_tests` 2, `commercial_fallback_and_spoiler_audit_tests` 2, `g140_voice_cast_bridge_audit_tests` 3, `g140_voice_cast_bridge_qa_tests` 3, `g141_voice_cast_qa` 3, `voice_bridge` 16)
