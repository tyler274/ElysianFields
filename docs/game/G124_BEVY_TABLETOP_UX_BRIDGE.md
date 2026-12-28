# G124 Bevy Tabletop UX Bridge

## Overview

`crates/ef-arena-bevy-gui/src/g124_tabletop_ux_bridge.rs` (`#![forbid(unsafe_code)]`,
`wasm32`-clean with default features) wires five G122-G123 tabletop UX modules into
`ArenaBevyGuiPlugin` via the idempotent `G124TabletopUxBridgePlugin` with zero
`Cargo.toml` or `Cargo.lock` changes (all five crates are existing dependencies).

## Wired Modules

| Module | Responsibility |
| --- | --- |
| `ef_tabletop_hand_layout::arena_fan_polish` | Curved Bezier hand fan, playable halos, hover elevation, auto-pass dimming |
| `ef_stack_trigger_ux::lifo_chain_and_apnap_reorder` | LIFO stack chain rail layout, same-seat APNAP trigger reorder, interrupt banner |
| `ef_mana_autotapper_ux::commander_autotap_solver` | Ranked Commander autotap preview honoring hold-up reservations |
| `ef_turn_phase_cinema_ux::phase_stops_and_fast_forward` | Phase-rail stops, fast-forward timeline, `reduced_motion` 0 ms instant cap |
| `ef_live_match_spectator_hud::commander_fow_and_ticker` | Anti-snipe 4-seat Fog-of-War delay buffer and spoiler-safe narrator ticker |

## System Schedule (`G124TabletopUxSystems`)

1. `SyncHandAndStack`: recomputes `fan_layout`, `stack_layout`, and `interrupt_banner`
   whenever `G124TabletopUxBridgeState::dirty` is set.
2. `SyncPhaseAndMana`: mirrors `reduced_motion` from `G115UnifiedGuiState` (when
   present) and updates `fast_forward_timeline`.
3. `SyncSpectatorAndDigest`: updates `latest_visible_frame` from
   `CommanderSpectatorDelayBuffer`, recomputes the deterministic FNV-1a 64-bit
   `snapshot_digest`, and increments `tick_count`.

## Verification

Run offline inside `nix develop` with `CARGO_BUILD_JOBS=2 -j 2`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy --offline -j 2 -p ef-arena-bevy-gui --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-bevy-gui`
- `cargo test --offline -j 2 -p ef-arena-bevy-gui --test g124_tabletop_ux_bridge_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests --test g73_full_suite_mount_tests`
- `python3 scripts/check_wall.py`
