# G140.394 Audit: `ef-audio-director`

## Scope
- Crate: `crates/ef-audio-director/src/`
- Branch: `feat/g140-audio-director-audit`
- Files updated:
  - `crates/ef-audio-director/src/commercial_audio_and_spoiler_gate.rs`
  - `crates/ef-audio-director/src/mixer.rs`
  - `crates/ef-audio-director/src/state_machine.rs`
  - `crates/ef-audio-director/src/lib.rs`
- Tests added:
  - `crates/ef-audio-director/tests/g140_audio_director_audit_tests.rs`
- Unchanged invariants:
  - `#![forbid(unsafe_code)]` intact in `src/lib.rs`
  - All 6 zero-escape `#[cfg(kani)]` harnesses across `weather_stem_and_hrtf.rs`, `commercial_audio_and_spoiler_gate.rs`, and `adaptive_soundscape_and_thunder_cues.rs` untouched
  - Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` preserved
  - Zero `Cargo.toml` / `Cargo.lock` / rules edits

## Findings & Fixes
1. **Missing bidi RLE control in spoiler scanner (`src/commercial_audio_and_spoiler_gate.rs`)**
   - `audio_cue_contains_spoiler` checked `U+202E` (RLO) and `U+2067` (RLI) when detecting reversed tokens, but omitted `U+202B` (RLE). Added `'\u{202B}'` to close that bypass.
2. **Unbounded active cue queue and non-finite gain conversion (`src/mixer.rs`, `src/lib.rs`)**
   - Added and re-exported `MAX_ACTIVE_CUES = 256`; `MixerState::trigger_cue` now evicts oldest cues when full.
   - `db_to_linear` now returns `0.0` on `NaN`, `-Inf`, `+Inf`, or overflowing outputs.
   - `DuckingEnvelope::current_attenuation_db` now guards against non-finite outputs and clamps to `<= 0.0`.
3. **Deserialized zero-meter divide-by-zero panic (`src/state_machine.rs`)**
   - `bar_index`, `bar_phase_millibeats`, and `beats_until_next_bar` divided/moduloed by `self.beats_per_bar * 1_000`, panicking if a deserialized `CombatMusicDirector` carried `beats_per_bar == 0`. Now guards with `self.beats_per_bar.max(1)`.

## Verified Notes
- All 9 `src/*.rs` files are strictly pure ASCII.
- Optional `bevy_plugin.rs` (`--features bevy-plugin`) left unedited and uncompiled for RAM hygiene.
