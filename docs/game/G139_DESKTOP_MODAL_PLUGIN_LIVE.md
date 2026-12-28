# G139.13 Live ModalParityPlugin Integration in Desktop Bevy GUI

## Scope

Mounts `ModalParityPlugin` live inside `ArenaBevyGuiPlugin` (`crates/ef-arena-bevy-gui/src/plugin.rs`)
with a dedicated absolute overlay root node (`ModalParityOverlayRootMarker`):

- **Startup**: `setup_modal_parity_overlay_root` spawns an initially hidden (`Display::None`)
  absolute overlay container (`left: 12px`, `top: 52px`, `width: 340px`, `ZIndex(60)`) so zero
  space is taken from `TopHudBarMarker`, `MainMenu`, or `LiveTabletop`.
- **Update**:
  - `modal_parity_escape_hotkey_system` emits `ModalParityAction::CloseAllModals` on `Escape`.
  - `sync_modal_parity_overlay_system` despawns prior children whenever state/open tab changes,
    keeping zero modal nodes while closed and strictly `<= 1` open panel (`Modes`, `Politics`,
    or `Replay`) with `Node` on every spawned entity (`0` `B0004` hierarchy warnings).
- **Non-regression**: preserves all existing headless tests (`g135_b0004`, `g138`, `g139`,
  `dab_1905`, `qa_desktop_client_ux_pass`, and `qa_gui_ux_playtest`).
