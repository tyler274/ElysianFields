# G140 Raytraced Audio Bevy Audit

Scope: `crates/ef-raytraced-audio-bevy/src/`

## Findings and Hardening Changes

1. **Queue cap and `NaN` eviction in `PendingThunderQueue` (`thunder.rs`)**:
   - Added `MAX_PENDING_THUNDER_ENTRIES` (`64`) and drained oldest entries on overflow in `enqueue()`.
   - Guarded `tick()` against non-finite `remaining_s` (previously `NaN <= COUNTDOWN_EPSILON_S` evaluated `false`, pinning corrupted entries indefinitely) and non-finite `elapsed_s`.

2. **Transient marker cap, `NaN` expiry, and color sanitization (`accessibility.rs`)**:
   - Capped `HudCompassArc::transient_markers` to `max_indicators` in `push_transient()`, sorted by descending intensity.
   - Evicted non-finite `age_s`/`lifetime_s` entries inside `AcousticPulseBuffer::decay` and `HudCompassArc::refresh`.
   - Clamped `band_color_hint` RGB channels into `[0.0, 1.0]` inside `push_hit` and `push_transient`.

3. **Non-finite `rt60_s`, `direct_gain`, and `muffle_cutoff_hz` guards (`weather_coupling.rs`)**:
   - Sanitized all three bands of `RoomAcoustics::rt60_s` to finite non-negative values in `compute_weather_audio_coupling` and `apply_weather_coupling_to_params`.
   - Guarded `params.muffle_cutoff_hz`, `params.direct_gain`, `params.room_volume_m3`, and `params.outdoor_factor` against `NaN`/`Inf` propagation.

4. **Finite pose sanitization (`plugin.rs`)**:
   - Added `sanitize_pose_vec3` in `resolve_pose` so corrupt `NaN`/`Inf` transforms fall back safely to origin / `-Z` forward / `+Y` up.

## Verified Clean

- Zero non-ASCII bytes across all files in `crates/ef-raytraced-audio-bevy/src/`.
- `#![forbid(unsafe_code)]`, zero `.unwrap()`/`.expect()`/`panic!` in production paths.
- Zero-escape Kani harnesses intact in `ray_bounce_and_absorption_bounds.rs`.

## Regression Tests

- `crates/ef-raytraced-audio-bevy/tests/g140_raytraced_audio_bevy_audit_tests.rs`:
  - `pending_thunder_queue_caps_entries_and_evicts_nan_remaining`
  - `accessibility_buffers_cap_transients_evict_nan_and_sanitize_colors`
  - `weather_coupling_sanitizes_non_finite_rt60_gain_and_cutoff`
