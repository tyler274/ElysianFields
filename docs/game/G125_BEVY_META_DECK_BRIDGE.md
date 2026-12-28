# G125 Bevy Meta, Search, Library, Upgrade, Matchmaker and Sideboard Bridge

## Overview

`crates/ef-arena-bevy-gui/src/g125_meta_deck_bridge.rs` (`#![forbid(unsafe_code)]`,
`wasm32`-clean with default features) wires six G125 meta-game and deck-management
modules into `ArenaBevyGuiPlugin` via the idempotent `G125MetaDeckBridgePlugin`
with zero `Cargo.toml` or `Cargo.lock` edits.

## Wired Modules

| Module | Responsibility |
| --- | --- |
| `ef_card_search_filter::commander_lapidary_facets` | Commander CI subset, gem-socket, intaglio, Rule-0 legality, and starter-protection facet search |
| `ef_library_scry_tutor_ux::commander_library_fow_and_tutor` | Multiset-conserving Scry/Surveil/Brainstorm queue and FoW Commander tutor search |
| `ef_deck_upgrade_advisor::lapidary_and_ante_advisor` | Ranked Lapidary upgrade queue, mana pip fixing diagnostics, and Ante loss-risk exposure |
| `ef_commander_matchmaker::rule0_pod_matcher` | Rule-0 banlist hash, visibility policy, and bracket Swiss 4-seat pod seating |
| `ef_deck_share_diff_ux::privacy_and_lapidary_export` | `EFPRIV1:` privacy-safe deck export/decode verifying redacted contracts |
| `ef_sideboard_bo3_ux::tournament_clock_and_wishboard` | Best-of-3 chess clock, anti-slow-play tracker, and Rule-0 10-card Commander wishboard |

## System Schedule (`G125MetaDeckSystems`)

1. `SyncSearchAndLibrary`: refreshes Commander facet search and FoW tutor results when
   `G125MetaDeckBridgeState::dirty` is set.
2. `SyncUpgradeAndMatchmaker`: recomputes Lapidary/Ante upgrade advice and Rule-0
   Swiss 4-pod seating.
3. `SyncShareClockAndDigest`: mirrors `current_chapter` from `G115UnifiedGuiState`,
   refreshes `EFPRIV1:` share-code round-trip projection, computes the deterministic
   FNV-1a 64-bit `snapshot_digest` via `ef_arena_deckbuilder_ui::fnv1a_64` (zero new
   `fnv1a_*` helpers), and advances `tick_count`.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy --offline -j 2 -p ef-arena-bevy-gui --all-targets -- -D warnings`
- `cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-bevy-gui`
- `cargo test --offline -j 2 -p ef-arena-bevy-gui --test g125_meta_deck_bridge_tests --test g124_progression_audio_bridge_tests --test g124_tabletop_ux_bridge_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests --test g73_full_suite_mount_tests`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
