# G144 Desktop Starter Precon Loader & 7-Tier VRAM Badge Parity

Pure-ASCII summary of the 1-click Desktop Deckbuilder starter precon loader and
canonical 7-tier VRAM badge strip in `crates/ef-arena-bevy-gui`.

## 1-Click "Load Starter Precon" Button

- **Action & marker**: added `ArenaButtonAction::LoadStarterPrecon` and `LoadStarterPreconButtonMarker` in `crates/ef-arena-bevy-gui/src/ui.rs` (re-exported from `src/lib.rs`).
- **Behavior**: clicking `"Load Starter Precon"` inside the Deckbuilder header bar immediately imports `crate::ruleset_bridge::SAMPLE_MTGA_COMMANDER_IMPORT` via `DeckbuilderInput::ImportUniversalDecklist` and bumps `ui_revision`, refreshing `G143AnalyticsHoverState` and `G143DeckPipsBannerMarker` with non-zero `Pips:` and `Curve:` counts.
- **Layout safety**: placed inside the existing `FlexWrap::Wrap` header bar with `flex_shrink: 0.0`, `Overflow::clip()`, pure-ASCII text, and `Node` on every parent entity (`B0004`-safe).

## Canonical 7-Tier VRAM Badge Parity (`2G..24G`)

- **Helper & markers**: added `canonical_vram_tier_badges()`, `VramTierBadgeStripMarker`, and `VramTierBadgeMarker` in `crates/ef-arena-bevy-gui/src/desktop_hub.rs` (re-exported from `src/lib.rs`).
- **Single source of truth**: reads `ef_live_settings::GpuVramTier::ALL` directly (`total_mib() / 1_024`, `usable_budget_mib()` with 10% OS/compositor reserve) with zero duplicate constants:
  - `2G`: `1844` MiB
  - `4G`: `3687` MiB
  - `6G`: `5530` MiB
  - `8G`: `7373` MiB
  - `12G`: `11060` MiB
  - `16G`: `14746` MiB
  - `24G`: `22119` MiB
- **Layout safety**: rendered inside `spawn_perf_hud_panel` in a wrapped `FlexWrap::Wrap` strip with `Overflow::clip()`, pure-ASCII labels, and `Node` on every parent entity (`B0004`-safe).

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_precon_vram_qa --test g144_desktop_weather_hud_qa --test g143_gui_analytics_hover_qa --test g142_kinetic_menu_settings_ux_qa`: PASS (`15/15`: `g144_desktop_precon_vram_qa` `2/2`, `g144_desktop_weather_hud_qa` `3/3`, `g143_gui_analytics_hover_qa` `6/6`, `g142_kinetic_menu_settings_ux_qa` `4/4`)
- `python3 scripts/check_wall.py`: PASS (`3890 file(s) scanned, 0 violations`)
