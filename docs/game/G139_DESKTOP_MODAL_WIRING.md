# G139.4 Desktop Modal Parity Interactive Wiring

## Scope

Wires interactive Bevy `Message` dispatch and strict mutual exclusion (`<= 1` open modal) on top of
`ef-arena-bevy-gui::modal_parity_panels`:

- **`ModalParityAction`** (`#[derive(Message)]`):
  - Open/close mutual exclusion: `OpenModal`, `ToggleModal`, `CloseAllModals` (`Escape`).
  - `Modes`: `DraftAdvancePick`, `StorySetChapter`, `WeatherSetDistanceMeters`, `WeatherSetWetness`.
  - `Politics`: `PoliticsSetTruce`, `PoliticsTickTruceTurn`, `PoliticsToggleGoad`,
    `PoliticsTransferMonarch`, `PoliticsToggleAnteEscrow`.
  - `Replay`: `ReplayStepBack`, `ReplayStepNext`, `ReplayTogglePlaying`, `ReplayPlay`,
    `ReplayPause`, `ReplayCycleSpeed`.
- **`apply_modal_parity_actions`** + **`ModalParityPlugin`**: registers `DesktopModalParityState`,
  `ModalParityAction`, and deterministic FIFO message handling on `Update`.
- **`spawn_open_modal_parity_panel`**: renders zero nodes when `open_modal` is `None` and strictly
  one modal section when `Some(tab)`, with `Node` on every parent/child container (`0` `B0004`).
