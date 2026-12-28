# VFX Timeline: Keyframe & Duration Bounds

Pure-integer guards for monotonic VFX keyframe timestamp ordering, active effect
slot capping, and opacity/intensity basis-point clamping in
`crates/ef-vfx-timeline/src/vfx_keyframe_and_duration_bounds.rs`.

## Components

- **Keyframe monotonicity & duration cap (`validate_keyframe_step_pure`, `validate_keyframe_timestamps_slice`, `validate_compiled_choreography_timestamps`)**:
  Reuses `CompiledChoreography`. Enforces `duration_ms <= MAX_VFX_DURATION_MS`
  (`30_000` ms), `next.t_ms >= prev.t_ms`, and `t_ms <= duration_ms`.
- **Active VFX cap clamping (`clamp_active_vfx_cap_pure`, `acquire_vfx_slots_bounded_pure`, `release_vfx_slots_bounded_pure`)**:
  Bounds active effect caps inside `1..=MAX_ACTIVE_VFX` (`128`, default `32`)
  with exact slot conservation (`granted + rejected == requested`).
- **Intensity/opacity clamping (`clamp_intensity_bps_pure`)**:
  Clamps raw opacity/intensity values strictly inside `0..=10_000` bps.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_vfx_keyframe_monotonic_and_duration_bounds`
- `proof_vfx_active_cap_and_opacity_bps_bounds`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-vfx-timeline -- --check`
- `cargo clippy -p ef-vfx-timeline --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-vfx-timeline --offline --locked -j 2`
- `cargo test -p ef-vfx-timeline --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
