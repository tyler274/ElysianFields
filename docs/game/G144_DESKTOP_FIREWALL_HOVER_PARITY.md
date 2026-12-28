# G144 Desktop Spoiler Firewall, Starter Safe Pills & Hover Summary Parity

Pure-ASCII summary of the always-visible `[SPOILER FIREWALL: ACTIVE]` +
`[STARTERS SAFE]` guarantee pills and the polished Tabletop `Card Hover:`
mana/type/keywords readout in `crates/ef-arena-bevy-gui`.

## Changes

- **Shared guarantee pills (`src/desktop_hub.rs`, `src/arena_polish.rs`, `src/lib.rs`)**:
  - Added `spawn_guarantee_pills_row`, `StoryGuaranteePillsMarker`,
    `PoliticsGuaranteePillsMarker`, `SpoilerFirewallPillMarker`, and
    `StartersSafePillMarker`.
  - Rendered `[SPOILER FIREWALL: ACTIVE]` + `[STARTERS SAFE]` inside both
    `spawn_story_panel` and `spawn_commander_politics_panel` with
    `FlexWrap::Wrap`, `flex_shrink: 0.0`, `Overflow::clip()`, pure-ASCII text,
    and `Node`-backed `B0004`-safe subtrees.
- **Tabletop card hover summary readout (`src/ui.rs`, `src/lib.rs`)**:
  - Added `format_card_hover_summary_readout` and
    `CardHoverSummaryReadoutMarker` inside `spawn_g143_card_hover_banner`,
    formatting `Card Hover: Mana <mana> | Type: <type> | Keywords: <kw>` while
    preserving existing title, shape-coded pip tag, and folded-reminder labels.
- **SystemParam safety**: zero new system parameters added to
  `arena_handle_button_interactions` or `arena_sync_ui_tree`.

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_firewall_hover_qa --test g144_desktop_lobby_rule0_qa --test g144_desktop_autopass_lapidary_qa --test g143_gui_analytics_hover_qa`: PASS (`12/12`: `g144_desktop_firewall_hover_qa` `2/2`, `g144_desktop_lobby_rule0_qa` `2/2`, `g144_desktop_autopass_lapidary_qa` `2/2`, `g143_gui_analytics_hover_qa` `6/6`)
- `python3 scripts/check_wall.py`: PASS (`3986 file(s) scanned, 0 violations`)
