# G144 Desktop Lobby Decklist Visibility & Rule-0 Sol Ring Parity

Pure-ASCII summary of the always-visible Lobby quick controls for Decklist
Visibility (`[OPEN / CLOSED]`) and 1-click Rule-0 `Ban Sol Ring` preview in
`crates/ef-arena-bevy-gui`.

## Changes

- **Lobby quick-controls row (`src/ui.rs`, `src/lib.rs`)**: added inside
  `spawn_lobby_rule0_panel` directly above `G143Rule0DiffBannerMarker` (visible
  whether `rule0_panel_open` is `false` or `true`) with `FlexWrap::Wrap`,
  `flex_shrink: 0.0`, `Overflow::clip()`, pure-ASCII text, and `Node`-backed
  `B0004`-safe subtrees:
  - `LobbyVisibilityTogglePillMarker` (`ArenaButtonAction::ToggleDecklistVisibility`):
    displays `"Decklists: [CLOSED]"` / `"Decklists: [OPEN]"`.
  - `Rule0BanSolRingPillMarker` (`ArenaButtonAction::Rule0ToggleHouseBanCard("Sol Ring")`):
    displays `"Rule-0: Ban Sol Ring"` / `"Ban Sol Ring: ON"`.
- **State sync fix (`src/ui.rs`)**: `ArenaButtonAction::ToggleDecklistVisibility`
  now also updates `session.rule0_draft_decklist_visibility`, keeping the
  visibility pill, `odds_persona`, and live `G143Rule0DiffBannerMarker` diff
  synchronized.
- **SystemParam safety**: reuses existing `ArenaButtonAction` variants with zero
  additional system parameters (staying well under Bevy's 16-parameter limit).

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_lobby_rule0_qa --test g144_desktop_precon_vram_qa --test g144_desktop_autopass_lapidary_qa --test g143_gui_analytics_hover_qa`: PASS (`12/12`: `g144_desktop_lobby_rule0_qa` `2/2`, `g144_desktop_precon_vram_qa` `2/2`, `g144_desktop_autopass_lapidary_qa` `2/2`, `g143_gui_analytics_hover_qa` `6/6`)
- `python3 scripts/check_wall.py`: PASS (`3945 file(s) scanned, 0 violations`)
