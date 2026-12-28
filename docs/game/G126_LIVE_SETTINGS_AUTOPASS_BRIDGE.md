# G126 Live Settings and Smart Auto-Pass Bridge

## Overview

`crates/ef-arena-bevy-gui/src/g126_live_settings_autopass_bridge.rs`
(`#![forbid(unsafe_code)]`, `wasm32`-clean with default features) mounts
`G126LiveSettingsAutopassBridgePlugin` idempotently inside `ArenaBevyGuiPlugin`
with zero `Cargo.toml` or `Cargo.lock` edits. It reuses
`ef_mtg_deckbuilder::DecklistVisibility` (zero duplicate visibility enum) and
`ef_arena_deckbuilder_ui::fnv1a_64` (zero local FNV-1a helpers).

## Capabilities

- **Zero-restart live settings** (`restarts_required == 0`):
  - `G126GraphicsPipelineMode` (`Dlss5NeuralSolari`, `DeferredPbr`, `WebGpuCompatible`)
  - `vram_budget_mib` clamped strictly to `512..=32_768` MiB
  - `raytraced_audio_enabled` toggle
  - `decklist_visibility` reusing `ef_mtg_deckbuilder::DecklistVisibility`
- **MTG Arena smart auto-pass**:
  - `evaluate_arena_autopass` emits `AutoPassPriority` only when the active
    priority seat has zero legal actions, auto-pass is enabled, full-control
    hold is off, and no stack interrupt occurred.
  - Opponents and seats with legal actions are never auto-passed.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -p ef-arena-bevy-gui --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-arena-bevy-gui --offline --locked -j 2`
- `cargo test -p ef-arena-bevy-gui --offline --locked -j 2 --test g126_live_settings_autopass_bridge_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
