# G140.274: Live Auto-Pass / Full Control HUD Badge

## Summary
Unified and polished the `LiveTabletop` top-toolbar Auto-Pass indicator in `crates/ef-arena-bevy-gui` so it reflects both `ArenaFullSuiteResource` / `G76UxResource` and `G126LiveSettingsAutopassState` without displaying contradictory states, overflowing, or introducing `B0004` hierarchy warnings.

## Changes
- `crates/ef-arena-bevy-gui/src/g126_live_settings_autopass_bridge.rs`:
  - Added pure `format_autopass_hud_badge(autopass_enabled: bool, full_control: bool) -> &'static str` enforcing `Full Control / Manual` precedence over `Auto-Pass: ON` / `Auto-Pass: OFF`.
  - Updated `apply_g126_live_settings_commands_system` to take `Option<ResMut<ArenaGuiSessionResource>>` and bump `ui_revision` only when `autopass_enabled` or `full_control_hold` changes (preserving standalone `MinimalPlugins` compatibility).
- `crates/ef-arena-bevy-gui/src/ui.rs`:
  - Added `AutoPassHudBadgeMarker` and wired optional `Res<G126LiveSettingsAutopassState>` into `arena_sync_ui_tree` / `spawn_live_tabletop`.
  - Replaced the previous `"Auto: ON"` / `"Auto: OFF"` pill label with the bounded, clip-safe `AutoPassHudBadgeMarker` pill (`max_width: Val::Px(148.0)`, `overflow: Overflow::clip()`, `flex_shrink: 1.0`, `min_width: Val::Px(0.0)`) colored amber (`Full Control / Manual`), emerald (`Auto-Pass: ON`), or muted (`Auto-Pass: OFF`).
- `crates/ef-arena-bevy-gui/src/lib.rs`: re-exported `format_autopass_hud_badge`.
- `crates/ef-arena-bevy-gui/tests/g140_autopass_hud_badge_tests.rs`: added headless Bevy UI tests covering the pure truth table, `LiveTabletop` toolbar clipping, `G73`/`G76`/`G126` live transitions, and zero `B0004` hierarchy violations.
