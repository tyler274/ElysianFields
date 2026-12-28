# G139.45 Desktop Modal Inner Action Controls

## Scope

Adds wrapped, clickable `Node` + `Interaction` action buttons inside each open modal parity panel
(`Modes`, `Politics`, `Replay`) emitting `ModalParityAction` through `modal_parity_inner_button_system`:

- **Modes**: `Pick Card`, `Reset Draft`, `Next Chapter`, `Strike Lightning` (cycles distance
  `343 -> 686 -> 1029 -> 85 -> 343` m with exact integer thunder delay `d * 1000 / 343` ms).
- **Politics**: `Add Truce`, `Tick Truce`, `Toggle Goad`, `Transfer Crown`, `Toggle Ante`
  (starter decks remain unconditionally protected).
- **Replay**: `Step Back`, `Step Next`, `Play/Pause`, `Cycle Speed` (`1x / 2x / 4x`).

Every spawned row and button carries explicit non-zero `Node` layout inside the `340px` overlay,
with zero Bevy `B0004` warnings and zero restricted tokens.
