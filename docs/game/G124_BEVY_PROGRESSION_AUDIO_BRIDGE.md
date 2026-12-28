# G124 Bevy Progression, Cosmetics, Weather Haptics and Voice Bridge

## Overview

`crates/ef-arena-bevy-gui/src/g124_progression_audio_bridge.rs` (`#![forbid(unsafe_code)]`,
`wasm32`-clean with default features) wires five G124 modules into `ArenaBevyGuiPlugin`
via the idempotent `G124ProgressionAudioBridgePlugin` with zero `Cargo.toml` or
`Cargo.lock` edits (all five crates are already dependencies of `ef-arena-bevy-gui`).

## Wired Modules

| Module | Responsibility |
| --- | --- |
| `ef_arena_deckbuilder_ui::rule0_privacy_and_protection_badges` | Rule-0 decklist privacy indicator (`Closed` default), override pills, unloseable starter-deck protection badge |
| `ef_deck_collection_manager::starter_vault_and_lapidary_stash` | Immutable starter deck vault, append-only permanent learned GemCAD/Intaglio designs, raid-satchel checkout |
| `ef_cosmetics_playmats::weather_and_intaglio_showcase` | Clamped weather playmat visual specs, `reduced_motion` flash cap, intaglio sleeve commercial licensing gate |
| `ef_tabletop_audio_haptics::weather_lapidary_spatial_cues` | `343 m/s` distance-delayed thunder audio/haptic cues, lapidary reveal chimes/haptics, auto-pass throttle |
| `ef_voice_emote_director::weather_and_commercial_cues` | `343 m/s` thunder banter scheduling, Commercial narrator fallback UUID, Book 5A Spoiler Firewall scrubbing |

## System Schedule (`G124ProgressionAudioSystems`)

1. `SyncProgressionAndVault`: recomputes Rule-0 privacy/override badges and starter-deck
   protection badges whenever `G124ProgressionAudioBridgeState::dirty` is set.
2. `SyncCosmeticsAndHaptics`: mirrors `reduced_motion` and listening mode from
   `G115UnifiedGuiState` and active weather parameters from `WeatherDirector` (when
   mounted), then rebuilds `WeatherIntaglioShowcaseReport`.
3. `SyncVoiceAndDigest`: rebuilds `WeatherCommercialCueBundle`, computes the
   deterministic FNV-1a 64-bit `snapshot_digest` via `ef_arena_deckbuilder_ui::fnv1a_64`,
   and advances `tick_count`.

## Commercial Licensing and Spoiler Gates

- Under `DistributionProfile::Commercial`, non-commercial intaglio sleeves report
  `BlockedFallbackApplied` and non-commercial cloned voices fail closed to the
  canonical fallback narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
- Lightning-to-thunder scheduling matches exact `343 m/s` propagation across both
  spatial audio/haptics and voice banter (`343 m` yields `1_000 ms` arrival delay).
- Book 1-4B voice lines pass through the Book 5A Spoiler Firewall before bundling.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy --offline -j 2 -p ef-arena-bevy-gui --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-bevy-gui`
- `cargo test --offline -j 2 -p ef-arena-bevy-gui --test g124_progression_audio_bridge_tests --test g124_tabletop_ux_bridge_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests --test g73_full_suite_mount_tests`
- `python3 scripts/check_wall.py`
