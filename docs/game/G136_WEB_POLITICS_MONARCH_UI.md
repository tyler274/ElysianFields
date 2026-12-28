# G136 Web Commander Politics, Goad, Monarch & Ante HUD

Summary of the live `#politics-modal` added to `crates/ef-wasm-web-client/web/`.

## Features Added

1. **Topbar Entry & Containment (`#politics-open-btn` / `#politics-modal`)**:
   - Registered in `ALL_MODAL_IDS` with Escape and close focus-trap support.
   - Styled with `overflow-x: hidden; max-height: calc(100vh - 48px);` and
     inner body scrolling so zero overflow occurs at `1318x768`.
2. **4-Seat Commander Truce / Deal Ledger**:
   - Select Seat A / Seat B (`Seat 1..=4`) and duration (`1..=6` turns).
   - Rejects self-deals cleanly. `Advance Turn` decrements all active
     countdowns monotonically and auto-expires deals at `0` turns.
3. **Goad Status Toggles**:
   - Per-opponent toggle buttons (`Seat 2`, `Seat 3`, `Seat 4`) displaying a
     highlighted `Goaded` pill when enabled.
4. **Monarch Crown Transfer**:
   - Single `monarchSeat` index across `Seat 1..=4` guaranteeing strictly `1/1`
     crown holder at all times.
5. **Ante / Wager Escrow Toggle**:
   - Explicit `Ante Escrow: ON/OFF` toggle paired with the permanent
     `Starter Decks Protected` badge.

## Verification

- Added `tests/g136_politics_monarch_ui_tests.rs` (3 regression tests).
- Preserved all existing `qa_w10`, `qa_w11`, `g133`, `g134`, and `g135` tests.
- Zero external URLs, pure offline clean-room assets.
