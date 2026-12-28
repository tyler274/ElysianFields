# G141.56 QA Report: Audiobook Cast Export & Ray-Traced Audio Bevy

## Scope

- Crates inspected and tested:
  - `crates/ef-audiobook-cast-export` (`tests/g141_audiobook_export_qa.rs`)
  - `crates/ef-raytraced-audio-bevy` (`tests/g141_rt_audio_bevy_qa.rs`)
- Zero `Cargo.toml`, `Cargo.lock`, or runtime source edits.

## Verified Invariants

### `ef-audiobook-cast-export`

- **Canonical narrator lock & licensing gate**: `CANONICAL_NARRATOR_UUID` equals `00613a3b-6460-4b4c-81df-13b06418310e`; `validate_narrator_lock` rejects marking the narrator `non_commercial_only`; `enforce_cast_licensing` fails closed under `DistributionProfile::Commercial` for cloned voices missing `design_prompt` or carrying a non-canonical fallback UUID, routes valid backed clones to `CANONICAL_NARRATOR_UUID` with `offline_asset_path == None`, and retains clones under `NonCommercial`.
- **Pure routing & cue bounds**: `resolve_voice_route_pure` / `resolve_voice_uuid` fail closed on invalid UUID shapes and Commercial clones; `clamp_audio_cue_window_pure` and `clamp_cue_gain_bps_pure` keep offsets, durations, end timestamps, and gains strictly within bounds with zero overflow on `u64::MAX` / `u16::MAX`.
- **Snapshot integrity & deterministic digests**: `export_studio_snapshot` produces identical `manifest_sha256` digests across repeated runs, rejects tampered snapshots via `verify_checksum()`, and `run_audiobook_cast_export_showcase()` passes all invariants with distinct Commercial vs NonCommercial SHA-256 digests.

### `ef-raytraced-audio-bevy`

- **Ray-bounce & absorption bounds**: `validate_bounce_depth_pure` and `validate_absorption_bps_pure` reject values above `MAX_BOUNCE_DEPTH` and `ABSORPTION_BPS_SCALE`; `reflect_energy_bps_pure` and `attenuate_multi_bounce_energy_pure` attenuate energy monotonically without overflow.
- **Coordinate sanitization**: `raytracer_dir_to_binaural_dir` flips listener-local `+Z` forward to `-Z` forward and falls back cleanly to `[0.0, 0.0, -1.0]` on `NaN`, infinite, or zero vectors; `direction_to_bearing_elevation` and `normalize_arc_position` sanitize non-finite inputs.
- **ECS buffer & thunder scheduling bounds**: `AcousticPulseBuffer` sanitizes non-finite constructor/decay/hit fields, clamps intensities and color hints to `[0.0, 1.0]`, preserves `max_pulses` sorted by intensity, and expires pulses on elapsed lifetime; `PendingThunderQueue` schedules exact `distance_m / 343.0` delays deterministically with identical entries and flash/crack state across repeated runs.

## Gaps Observed

- No blocking bugs were encountered during QA execution.

## Verification

Offline gates executed inside `nix develop`:
- `cargo fmt -p ef-audiobook-cast-export -p ef-raytraced-audio-bevy -- --check`
- `cargo clippy -j 2 --offline --locked -p ef-audiobook-cast-export -p ef-raytraced-audio-bevy --all-targets -- -D warnings`
- `cargo test -j 2 --offline --locked -p ef-audiobook-cast-export -p ef-raytraced-audio-bevy --lib --tests`
- `python3 scripts/check_wall.py`
- Pure-ASCII and clean-room scan over all 3 added files.
