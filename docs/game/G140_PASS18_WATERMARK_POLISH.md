# G140 Pass 18 Watermark Polish

## Problem (Desktop Vulkan Visual QA Pass #18)
In `02_deckbuilder.png` and `03_lobby_rule0.png`, the slanted kinetic ghost
watermarks (`DECKBUILDER` and `POD LOBBY`) overlapped the left-aligned header
text because `spawn_kinetic_ghost_layer` in
`crates/ef-arena-bevy-gui/src/kinetic_foreground.rs`:
1. Anchored every role at `left: Val::Px(12.0), top: Val::Px(-4.0)` with an
   additional `UiTransform` translation of `(12.0, -4.0)`.
2. Computed a clamped `opacity` (`0.03..=0.16`) for `KineticGhostTypography`
   but passed raw `colors.watermark` (up to `0.28` alpha) into `TextColor`.

## Fix
- Added pure `const fn kinetic_ghost_placement(role: KineticPanelRole)` in
  `crates/ef-arena-bevy-gui/src/kinetic_foreground.rs`:
  - Preserves `MainMenuShell` (`ELYSIAN FIELDS`) placement unchanged to retain
    `01_main_menu.png` clarity.
  - Right-anchors `LobbyShell` (`POD LOBBY`) and `DeckbuilderHeader`
    (`DECKBUILDER`) at `right: 16px, top: -2px` with zero extra horizontal
    translation (`offset_px: [0.0, 0.0]`), slightly tighter font sizes
    (`26px` / `24px`), and a `0.09` opacity cap so they stay clear of the
    top-left header text.
- Applied the clamped `opacity` directly via
  `colors.watermark.with_alpha(opacity)` in `TextColor`.
- No wrapper nodes were added, preserving zero Bevy `B0004` hierarchy warnings.

## Verification
- Added unit tests in `kinetic_foreground::ghost_watermark_tests`:
  - `lobby_and_deckbuilder_watermarks_clear_top_left_header_and_cap_opacity`
  - `spawn_kinetic_ghost_layer_applies_clamped_opacity_and_right_anchor`
- All offline gates run on `ef-arena-bevy-gui` (`fmt`, `clippy --lib --tests
  -D warnings`, `cargo test --lib`, `check_wall.py`, DRY ratchet, and
  clean-room scan).
