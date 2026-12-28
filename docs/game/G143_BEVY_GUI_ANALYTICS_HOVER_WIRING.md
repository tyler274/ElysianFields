# G143 Bevy GUI Analytics, Rule-0 Diff, and Card Hover Explainer Wiring

## Scope

Branch: `feat/g143-bevy-gui-analytics-hover` (base `901bac9b`).
Crate modified: `ef-arena-bevy-gui`.
No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Dependency Audit

- `ef-mtg-deckbuilder` and `ef-format-ruleset-engine` are unconditional dependencies of `ef-arena-bevy-gui`.
- `ef-arena-table-ux` is optional behind `feature = "native-window"`.
- `ef-card-renderer-core` and `ef-arena-ux` are unconditional dependencies of `ef-arena-bevy-gui`.

To preserve zero `Cargo.toml` edits while supporting both headless default builds and native desktop builds, `G143AnalyticsHoverState` always populates the pure-ASCII `GuiCardHoverSummary` (reusing `ef_card_renderer_core::build_hover_card_fit_summary` and `ef_arena_ux::{extract_mechanics_from_text, build_explainer_stack_bounded}`), and additionally populates `table_ux_tooltip: Option<ef_arena_table_ux::CardHoverExplainerTooltip>` under `#[cfg(feature = "native-window")]`.

## Deliverables

1. `crates/ef-arena-bevy-gui/src/g143_analytics_hover_bridge.rs` (re-exported in `src/lib.rs`, mounted in `src/plugin.rs::ArenaBevyGuiPlugin`):
   - `G143AnalyticsHoverBridgePlugin` and chained `G143AnalyticsHoverSystems` (`SyncDeckAnalytics`, `SyncRule0Diff`, `SyncCardHoverExplainer`).
   - `G143AnalyticsHoverState` resource carrying:
     - Live `DeckAnalyticsPreview` (`deck_analytics`) plus pure-ASCII `mana_curve_summary` and `pips_badge_summary` refreshed whenever active deckbuilder contents or catalog length change.
     - Live `Rule0InstantDiffPreview` (`rule0_diff`) comparing `session.active_ruleset` vs `session.rule0_draft` + `session.rule0_draft_decklist_visibility`, with scrubbed `rule0_summary_line`, `starter_floor_safe`, and fail-closed `"Invalid Rule-0 draft"` handling for invalid format slugs.
     - Live `GuiCardHoverSummary` (`active_hover`) synced from `session.gui.inspected_card()` on `ArenaScreen::LiveTabletop` / `ArenaScreen::Deckbuilder`, auto-cleared when leaving eligible screens or unhovering, plus `#[cfg(feature = "native-window")]` `table_ux_tooltip`.
     - Deterministic `snapshot_digest` updated on state changes only (no unnecessary per-frame recomputation).

2. `crates/ef-arena-bevy-gui/tests/g143_gui_analytics_hover_qa.rs` (`#![forbid(unsafe_code)]`, 3 tests):
   - `deckbuilder_live_analytics_updates_mana_curve_and_pips_on_deck_edit`
   - `lobby_rule0_draft_produces_instant_diff_and_handles_invalid_format`
   - `card_hover_explainer_syncs_live_and_clears_across_screen_changes`

## Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g143_gui_analytics_hover_qa --test g142_kinetic_menu_settings_ux_qa --test g115_unified_mount_tests`: PASS (`10/10`)
  - `g115_unified_mount_tests`: `3/3`
  - `g142_kinetic_menu_settings_ux_qa`: `4/4`
  - `g143_gui_analytics_hover_qa`: `3/3`
- `python3 scripts/check_wall.py`: PASS (`3701 file(s) scanned, 0 violations`)

## G143.40 Visible Bevy UI Widgets

Branch: `feat/g143-bevy-gui-visible-analytics-widgets` (base `f39bc40e`).
Files updated: `src/ui.rs`, `src/plugin.rs`, `src/lib.rs`, `tests/g143_gui_analytics_hover_qa.rs`, and this document.
No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

### Widgets Wired in `src/ui.rs`

1. **Deckbuilder (`G143DeckPipsBannerMarker`)**:
   - Compact slim strip right under the Deckbuilder header displaying live pure-ASCII `Pips: W:.. U:.. B:.. R:.. G:.. | C:.. M:.. L:..` and `Curve: 0:.. 1:.. ... 7+:..` whenever non-empty (`overflow: Overflow::clip()`, `flex_shrink: 0.0`).
2. **Lobby / Rule-0 (`G143Rule0DiffBannerMarker`)**:
   - Compact banner inside `spawn_lobby_rule0_panel` rendered before the collapsed early return so it remains visible both collapsed and expanded. Displays `Rule-0 Diff: <summary>` alongside color-coded `[STARTERS SAFE]` (emerald), `[CHECK STARTERS]` (amber), or `[INVALID DRAFT]` (crimson).
3. **Live Tabletop (`G143CardHoverBannerMarker`)**:
   - Compact pill inside `float_area` below the persona narrator ticker (clear of `KeywordInspectorStrip` at bottom-right and the bottom hand fan). Appears only while `G143AnalyticsHoverState::active_hover` is `Some(...)`, showing pure-ASCII `Hover: <title>`, type line, shape-coded pip tags (up to 5), folded reminder count, and bounded keyword count.

### Sync Ordering & Refresh

- `src/plugin.rs` orders `G143AnalyticsHoverSystems::SyncDeckAnalytics` `.after(arena_sync_screen_state)` and `G143AnalyticsHoverSystems::SyncCardHoverExplainer` `.before(arena_sync_ui_tree)` so single-tick updates reflect live UI changes immediately.
- `arena_sync_ui_tree` also tracks `Local<Option<u64>>` for `G143AnalyticsHoverState::snapshot_digest` on `Deckbuilder`, `MultiplayerLobby`, and `LiveTabletop` without mutating `session.ui_revision`.

### G143.40 Verification

All commands ran offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g143_gui_analytics_hover_qa --test g142_kinetic_menu_settings_ux_qa --test g115_unified_mount_tests`: PASS (`13/13`)
  - `g115_unified_mount_tests`: `3/3`
  - `g142_kinetic_menu_settings_ux_qa`: `4/4`
  - `g143_gui_analytics_hover_qa`: `6/6` (added `visible_deckbuilder_pips_banner_renders_and_updates_without_b0004`, `visible_lobby_rule0_diff_banner_renders_collapsed_and_invalid_states`, `visible_tabletop_hover_banner_appears_on_inspect_and_clears_when_idle`)
- `python3 scripts/check_wall.py`: PASS (`3790 file(s) scanned, 0 violations`)
