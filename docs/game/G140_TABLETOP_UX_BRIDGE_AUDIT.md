# G140.289 Audit and Fix: `g124_tabletop_ux_bridge`

Pure-ASCII audit of `crates/ef-arena-bevy-gui/src/g124_tabletop_ux_bridge.rs` covering pure-ASCII labels, non-finite transform/scale safety, `B0004` UI hierarchy hygiene, and match-restart state resets.

## Findings

1. **Pure-ASCII & clean-room hygiene (PASS)**: All 386 original lines of `g124_tabletop_ux_bridge.rs` are 100% pure ASCII with zero `unsafe`, zero em dashes, zero local paths, and zero gated tokens.
2. **Non-finite transform/scale safety (PASS)**: All bridge state and digest math uses integer basis points and unsigned integers (`u64`, `u16`, `i32`); zero `f32`/`f64` or `Transform::` values exist in the module.
3. **`B0004` UI hierarchy hygiene (PASS)**: Plugin registers only an ECS `Resource` and chained `Update` systems; spawns zero Bevy UI entities, `with_children`, or `ChildOf` relationships.
4. **Match-restart state reset (FIXED)**: Previously `G124TabletopUxBridgeState` had no helper to clear match-scoped state inside a persistent Bevy `App`, risking stale hand cards, stack nodes, interrupt banners, autotap previews, delayed spectator frames, and ticker lines across matches.
   - Added `G124TabletopUxBridgeState::reset_for_new_match(&mut self)` clearing all match-scoped fields (including replacing `spectator_buffer` with a fresh `CommanderSpectatorDelayBuffer::new(CommanderFowConfig::default())`, resetting `current_step` to `ArenaStopStep::Upkeep`, clearing `last_autotap_plan`/`latest_visible_frame`/`latest_ticker_line`, resetting `tick_count` to `0` and `snapshot_digest` to `FNV_OFFSET_BASIS`, and marking `dirty = true`) while preserving user preferences (`fan_config`, `stack_params`, `step_context`, `transition_style`, `motion_prefs`).

## Files Changed

- `crates/ef-arena-bevy-gui/src/g124_tabletop_ux_bridge.rs`: added `reset_for_new_match(&mut self)`.
- `crates/ef-arena-bevy-gui/tests/g140_tabletop_ux_bridge_audit_tests.rs`: 3 integration tests verifying pure-ASCII / integer-only / `B0004`-free invariants, full match-state reset with preference preservation, and deterministic identical digests across repeated restarts.
- `docs/game/G140_TABLETOP_UX_BRIDGE_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 10.60s)
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_tabletop_ux_bridge_audit_tests --test g124_tabletop_ux_bridge_tests --offline --locked`: PASS (6/6: 3/3 `g124_tabletop_ux_bridge_tests`, 3/3 `g140_tabletop_ux_bridge_audit_tests`)
- `python3 scripts/check_wall.py`: PASS (3239 file(s) scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room diff scan: PASS
