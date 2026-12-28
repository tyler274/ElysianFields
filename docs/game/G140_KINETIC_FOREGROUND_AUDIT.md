# G140.308 Audit Report: `kinetic_foreground`

Pure-ASCII audit and hardening report for `crates/ef-arena-bevy-gui/src/kinetic_foreground.rs` covering kinetic animation math, reduced-motion / 0 ms skip invariants, non-finite `dt`/time/opacity/offset clamping, watermark placement guards, `B0004` UI hierarchy hygiene, and pure-ASCII diagnostics.

## Scope

- Modified: `crates/ef-arena-bevy-gui/src/kinetic_foreground.rs`
- Added: `crates/ef-arena-bevy-gui/tests/g140_kinetic_foreground_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII, zero forbidden tokens)
- Zero `Cargo.toml`, `Cargo.lock`, or `assets/rules/` edits.

## Findings and Fixes

1. **Non-finite animation progress & `elapsed_secs` propagation**:
   - `f32::NAN.clamp(0.0, 1.0)` returns `NaN`, so corrupted `wipe_progress`, `slash_sweep_progress`, `wipe_raw_progress`, `wipe_angle_deg`, or `elapsed_secs` could propagate `Val::Percent(NaN)` into wipe/slash overlays or leave `tick()` stuck.
   - Fix: added `clamp_unit_finite(f32) -> f32` (maps non-finite values to `0.0`), self-healed non-finite `elapsed_secs`, `wipe_raw_progress`, `wipe_progress`, `slash_sweep_progress`, and `wipe_angle_deg` inside `KineticForegroundState::tick`, and routed wipe/slash UI width and rotation computations through finite guards.
2. **Non-finite `snap_to_rest()` spring targets**:
   - `KineticSpringControl::snap_to_rest` previously called `.clamp(...)` directly on `target` values, allowing `NaN` targets to corrupt spring state.
   - Fix: guard each target with `.is_finite()` falling back to `(1.0, 0.0, 0.0)`.
3. **Non-finite watermark tilt & opacity guards**:
   - Guarded `preset.title_tilt_deg`, `placement.max_opacity`, and `preset.palette.watermark[3]` in `spawn_kinetic_ghost_layer` against non-finite values.
4. **Unbounded `pending_sfx` queue**:
   - Added `MAX_PENDING_SFX` (`64`) and drained oldest entries on overflow in `KineticForegroundState::enqueue_sfx` while keeping cumulative `sfx_counts` exact.
5. **Pure-ASCII, watermark clearance, and `B0004` hygiene**:
   - Confirmed zero non-ASCII bytes in `kinetic_foreground.rs`.
   - Verified `LobbyShell` and `DeckbuilderHeader` watermarks stay bottom-right (`left: None, top: None, right: 18px, bottom: 14px, max_opacity: 0.08`).
   - Verified every spawned parent entity with `Children` across theme controls, starburst strip, callout rail, and ghost layers carries `Node`.

## Regression Coverage

`crates/ef-arena-bevy-gui/tests/g140_kinetic_foreground_audit_tests.rs`:
1. `non_finite_foreground_state_self_heals_on_tick_and_renders_finite_ui`
2. `spring_snap_to_rest_sanitizes_nan_targets_and_sfx_queue_caps`
3. `reduced_motion_skip_watermarks_and_ui_hierarchy_have_zero_b0004`

## Verification Gates

Run offline and locked via `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:
- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_kinetic_foreground_audit_tests --test kinetic_foreground_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room pure-ASCII, forbidden-path, and gated-token diff scan
