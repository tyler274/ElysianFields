# G125 Bevy Board, Combat, Ruleset, Tutorial and Replay Bridge

## Overview

`crates/ef-arena-bevy-gui/src/g125_board_combat_tutorial_bridge.rs`
(`#![forbid(unsafe_code)]`, `wasm32`-clean with default features) wires five G125
modules into `ArenaBevyGuiPlugin` via the idempotent
`G125BoardCombatTutorialBridgePlugin` with zero `Cargo.toml` or `Cargo.lock` edits.

## Wired Modules

| Module | Responsibility |
| --- | --- |
| `ef_arena_board_presets::commander_weather_and_escrow` | 4-seat escrow tray rects, weather presets with `reduced_motion` cap, bounded token batching |
| `ef_combat_choreography_ux::kinetic_combat_juice` | Keyword slash curves, hit-stop caps, `343 m/s` lethal thunder sync, intaglio finisher VFX |
| `ef_format_ruleset_engine::rule0_presets_and_diff` | 5 Rule-0 admin presets, conflict-rejected house overrides, starter-deck legality floor |
| `ef_interactive_tutorial_flow::commander_onboarding_lessons` | 4-module / 12-step Commander onboarding progress track preserving starter and design counts |
| `ef_replay_match_theater::commander_gauntlet_replay` | Deterministic 4-seat gauntlet replay verification, highlight bookmarks, and Fog-of-War zero-leak audit |

## System Schedule (`G125BoardCombatTutorialSystems`)

1. `SyncBoardAndCombat`: mirrors `reduced_motion` from `G115UnifiedGuiState` and weather
   presets from `WeatherDirector`, then rebuilds `CommanderWeatherEscrowBundle` and
   `CombatJuicePlan`.
2. `SyncRulesetAndTutorial`: recomputes `Rule0PresetDiffReport` against protected
   starter-deck card names.
3. `SyncReplayAndDigest`: computes the deterministic FNV-1a 64-bit `snapshot_digest`
   via `ef_arena_deckbuilder_ui::fnv1a_64` (zero new `fnv1a_*` helpers) and increments
   `tick_count`.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy --offline -j 2 -p ef-arena-bevy-gui --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-bevy-gui`
- `cargo test --offline -j 2 -p ef-arena-bevy-gui --test g125_board_combat_tutorial_bridge_tests --test g125_meta_deck_bridge_tests --test g124_progression_audio_bridge_tests --test g124_tabletop_ux_bridge_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests --test g73_full_suite_mount_tests`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
