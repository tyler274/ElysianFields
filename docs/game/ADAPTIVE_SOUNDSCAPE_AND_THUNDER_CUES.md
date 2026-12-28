# Adaptive Soundscape & Thunder Cues

`ef-audio-director::adaptive_soundscape_and_thunder_cues` provides pure-integer, zero-Bevy, `wasm32`-clean adaptive audio mixing and acoustic scheduling atop the existing `commercial_gate`, `commercial_audio_and_spoiler_gate`, and `weather_stem_and_hrtf` modules.

## Components

- **7-Stem Adaptive Crossfade Matrix**: `target_stem_gains_bps` defines basis-point (`0..=10_000`) gain targets for `MainMenu`, `Deckbuilder`, `Lobby`, `TabletopCalm`, `CombatClimax`, and `StackTension` across 7 stem slots (`AmbientBed`, `MelodyLead`, `RhythmPulse`, `CombatPercussion`, `StackOstinato`, `WeatherAmbience`, `UiResonance`). `step_stem_gains_bps` reuses `crossfade_stem_bps` for bounded, monotonic, overshoot-free transitions.
- **Acoustic Thunder-Delay Cue Scheduler**: `thunder_delay_ms_with_speed` computes `distance_m * 1000 / speed_of_sound_m_s` with strict bounds (`speed_of_sound_m_s` in `300..=380` m/s, `distance_m <= 20_000` m), preventing divide-by-zero and overflow. `schedule_thunder_cue` adds the delay to `flash_time_ms` with saturating arithmetic.
- **Commercial Narrator Fallback UUID Guard**: `resolve_soundscape_narrator_uuid` delegates to `enforce_commercial_voice_uuid`, failing closed to `CANONICAL_NARRATOR_FALLBACK_ID` (`00613a3b-6460-4b4c-81df-13b06418310e`) for restricted or malformed voice UUIDs under `DistributionProfile::Commercial`.

## Formal Proof Harnesses

- `kani_stem_crossfade_bounded_and_monotonic`: verifies every stem stays inside `0..=10_000` bps and moves monotonically toward target without overshoot.
- `kani_thunder_delay_safe_and_monotonic`: verifies domain validation, zero-panic integer division, and non-decreasing delay in distance.
