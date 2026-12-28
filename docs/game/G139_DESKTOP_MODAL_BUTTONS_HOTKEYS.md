# G139.31 Desktop Modal Toggle Buttons and Hotkeys

## Scope

Adds a compact, non-overlapping toggle bar and `F7` / `F8` / `F9` keyboard shortcuts driving
`ModalParityAction::ToggleModal(...)` inside `ef-arena-bevy-gui`:

- **Toggle bar (`ModalParityToggleBarMarker`)**:
  - Screen-aware positioning via `modal_parity_layout_for_screen` (`left: 12px`, `height: 24px`,
    `ZIndex(61)`):
    - `MainMenu`: `Display::None` to clear the decorative `ELYSIAN FIELDS` watermark while
      `F7`/`F8`/`F9`/`Escape` remain active (overlay anchor at `top: 74px`).
    - `LiveTabletop`: `Display::Flex` at `top: 86px` (below banter ticker at `y = 54..80`; overlay
      at `top: 114px`).
    - `Deckbuilder`, `MultiplayerLobby`, `MulliganModal`, and other screens: `Display::None` to
      clear header/`Save Deck` controls while `F7`/`F8`/`F9`/`Escape` remain active (overlay at
      `top: 74px`).
  - Three explicit non-zero `Node` buttons (`Modes [F7]`, `Politics [F8]`, `Replay [F9]`) with
    active border highlight (`COLOR_GOLD` vs `COLOR_BORDER_MUTED`).
  - Zero `B0004` hierarchy warnings and zero duplicate `ArenaButtonAction` entries.
- **Hotkeys**:
  - `F7`: toggle `Modes` (`Draft / Story / Weather`).
  - `F8`: toggle `Politics` (`Truce / Goad / Monarch / Ante`).
  - `F9`: toggle `Replay` (`T1..=T8`).
  - `Escape`: close all open parity modals (`CloseAllModals`).
