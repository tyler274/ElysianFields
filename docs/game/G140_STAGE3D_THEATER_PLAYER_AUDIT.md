# G140 Stage3D Theater Player Audit

Audit and hardening of `crates/ef-stage3d-theater-player/src/` with focused
regression tests in
`crates/ef-stage3d-theater-player/tests/g140_stage3d_theater_player_audit_tests.rs`.

## Findings & Fixes

1. **Fail-closed `volume_book_ordinal` on `book-0` / `book-00` (`src/timeline.rs`)**:
   - `book-0` and `book-00` previously parsed to ordinal `0`, bypassing
     `max_unlocked_book = 1` gating.
   - Filtered parsed ordinals to `n >= 1`, returning `u32::MAX` otherwise.
2. **Canonical `NaN` hashing (`src/timeline.rs`)**:
   - `fnv1a_f32` now canonicalizes all `NaN` payloads to `f32::NAN` alongside
     `-0.0 -> 0.0` normalization for bit-stable digests.
3. **Destination cue spoiler/flag guard (`src/destination_cues.rs`)**:
   - `map_theater_frame_to_destination_cue` now rejects frames with
     `!frame.spoiler_safe` or unsafe/non-ASCII `frame.speaker_display_name`
     with `TheaterPlayerError::SpoilerFirewallBreach`.
4. **Non-finite telemetry clamping (`src/pmx_stage_actor.rs`)**:
   - Guarded `wetness_diffuse_scale`, `peak_skindentation_pressure`,
     `max_trough_depth_m`, `max_bulge_weight_m`, and `total_water_mass_kg`
     against `NaN`/`Inf` before clamping.
5. **Pure-ASCII diagnostics (`src/bevy_plugin.rs`)**:
   - Added `scrub_ascii_diag` for `Stage3dTheaterResource::last_error`.
   - Verified all 7 `src/*.rs` files are 100% pure ASCII with zero literal
     gated tokens and zero `unsafe`.
