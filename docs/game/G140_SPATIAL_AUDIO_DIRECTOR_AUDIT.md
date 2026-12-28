# G140 Spatial Audio Director Audit (`ef-spatial-audio-director`)

Scope: Audit and harden `crates/ef-spatial-audio-director/src/` covering
3D VBAP/stereo/ITD panning, `wrap_angle_pi` termination, spatial mixer
duration/OOM bounds, Bevy plugin safety, Commercial narrator UUID
preservation, and pure-ASCII hygiene.

## Findings & Fixes

1. **Infinite loop hang in `wrap_angle_pi` (`src/pan.rs`)**
   - Previously `while a > PI { a -= 2.0 * PI; }` looped forever for large finite
     inputs such as `1.0e30_f32` or `f32::MAX` because `2.0 * PI` falls below the
     floating-point ULP.
   - Fix: Replaced the loop with constant-time `f64::rem_euclid(TAU)` reduction.

2. **Overflowing relative distance in `compute_spatial_pan_from_basis` (`src/pan.rs`)**
   - Subtracting finite opposite-extreme positions (`f32::MAX - (-f32::MAX)`)
     overflowed `delta` and `distance_m` to `f32::INFINITY`.
   - Fix: Return `SpatialAudioError::InvalidSourcePosition` when `!delta.is_finite()`
     or `!distance_m.is_finite()`.

3. **Unbounded mix duration / OOM risk (`src/mixer.rs`, `src/lib.rs`)**
   - Added `MAX_MIX_DURATION_MS = 300_000` (5 minutes), enforced in
     `SpatialMixerConfig::validate()`, and switched frame-count conversions in
     `render_spatial_mix` to `usize::try_from`.

4. **Panic-free cache return & finite volume clamping (`src/bevy_plugin.rs`)**
   - Replaced `self.last_rendered_mix.as_ref().expect(...)` with
     `self.last_rendered_mix.insert(rendered)`.
   - Guarded `snapshot.pan.attenuation_gain` with `.is_finite()` before clamping
     in `playback_settings_for` and `sync_spatial_audio_state`.

5. **Pure-ASCII doc/comment cleanup (`src/mixer.rs`, `src/pan.rs`, `src/report.rs`)**
   - Replaced literal non-ASCII symbols (`U+2248`, `U+00B0`, `U+00D7`, `U+00B7`)
     with ASCII (`~`, `deg`, `x`, `-`). All 7 `src/*.rs` files are now 100% pure ASCII.

## Verified Clean

- `#![forbid(unsafe_code)]`, Commercial narrator UUID
  `00613a3b-6460-4b4c-81df-13b06418310e` preserved, and both zero-escape Kani
  harnesses in `emitter_and_thunder_delay_bounds.rs` remain intact.

## Verification

- Added `crates/ef-spatial-audio-director/tests/g140_spatial_audio_director_audit_tests.rs` (2 tests).
- Verified offline locked gates: `cargo fmt --check`, `cargo clippy --lib --tests -D warnings`,
  focused `cargo test`, `scripts/check_wall.py`, `scripts/audit_dry_duplication.py --ratchet`,
  and clean-room diff scan.
