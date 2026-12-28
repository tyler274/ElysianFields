# G140.285 Audit and Fix: `tabletop_3d_bridge`

Pure-ASCII audit and hardening of `crates/ef-arena-bevy-gui/src/tabletop_3d_bridge.rs` covering camera framing, `Tonemapping::AcesFitted` fallback, non-finite transform and delta-time safety, `B0004` hierarchy hygiene, and pure-ASCII labels.

## Findings

1. **Pure-ASCII & clean-room hygiene (PASS)**: All 963 original lines of `tabletop_3d_bridge.rs` are 100% pure ASCII with zero `unsafe`, zero em dashes, zero local paths, and zero gated tokens.
2. **Camera framing (PASS)**: `configure_commander_overview_camera` sets `TableViewportMode::CommanderAdaptiveSeats`, `CameraFocusTarget::Overview`, eye `[0.0, 9.8, 12.6]`, and look-at `[0.0, 0.15, -0.35]` (finite, elevated above board, non-degenerate view vector).
3. **`Tonemapping::AcesFitted` fallback (PASS)**: `sync_tabletop_3d_from_session` inserts `Tonemapping::AcesFitted` on any `Tabletop3dCamera` entity not already using `AcesFitted`, preventing missing `tonemapping_luts` ktx2 magenta output.
4. **Non-finite `dt_secs` and transform guards (FIXED)**:
   - Previously `time.delta_secs().clamp(1.0 / 240.0, 0.05)` let `f32::NAN` pass straight through into `time_step.dt_secs` because `f32::NAN.clamp(...)` returns `NaN`.
   - Added `sanitize_dt_secs` (falling back to `1.0 / 60.0` for non-finite values, otherwise clamping to `[1.0 / 240.0, 0.05]`), `sanitize_slab_pos` (replacing any non-finite coordinate with `0.0`), and `sanitize_elevation` (replacing non-finite elevation with `0.0`).
   - Wired all three helpers into `sync_tabletop_3d_from_session` before writing `sync_index.positions_by_object`, `SwarmClusterTransform`, and `Transform::from_xyz`.
   - Left existing synced entities' `Transform` untouched so `SwarmClusterTransform` interpolation is preserved.
5. **`B0004` hierarchy & entity cleanup (PASS)**: Spawns flat root 3D entities with zero `with_children` / `ChildOf` UI attachment; removes and despawns stale keys from `Tabletop3dSyncIndex`.

## Files Changed

- `crates/ef-arena-bevy-gui/src/tabletop_3d_bridge.rs`: added `sanitize_dt_secs`, `sanitize_slab_pos`, `sanitize_elevation`, wired them into `sync_tabletop_3d_from_session`, and added unit test `sanitize_dt_secs_and_slab_pos_reject_non_finite`.
- `crates/ef-arena-bevy-gui/tests/g140_tabletop_3d_bridge_audit_tests.rs`: added default-feature contract tests plus a `#[cfg(feature = "native-window")]` headless Bevy test verifying `Tonemapping::AcesFitted` replacement and finite spawned `Transform` values.
- `docs/game/G140_TABLETOP_3D_BRIDGE_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_tabletop_3d_bridge_audit_tests --offline --locked`: PASS (2/2 default-feature contract tests; `#[cfg(feature = "native-window")]` runtime test not executed under default features)
- `python3 scripts/check_wall.py`: PASS (0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room diff scan: PASS
