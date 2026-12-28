# G138.16 Desktop Modal Parity Panels

## Scope

Adds deterministic Bevy `0.20.1` parity state (`DesktopModalParityState`) and a headless-safe
HUD panel builder (`spawn_modal_parity_panel`) inside `ef-arena-bevy-gui::modal_parity_panels`
matching the three verified Browser modal contracts:

1. **Modes (`Draft / Story / Weather`)**:
   - 8-seat draft pack/pick rollover (`P1P1..=P3P15`, seat rotation modulo `8`).
   - 6-chapter HSR story campaign selector clamped to `1..=6` with `Spoiler Firewall: Active`
     badge and zero literal restricted tokens.
   - Surface wetness tier (`Dry`, `Damp`, `Wet`, `Storm`) with exact integer lightning-to-thunder
     acoustic delay `distance_m * 1000 / 343` ms.

2. **Politics (`Truce / Goad / Monarch / Ante`)**:
   - 4-seat truce countdown ledger auto-expiring at `0`.
   - Per-seat `Goaded` combat flags.
   - Strictly single-holder Monarch crown transfer (`0/1 Active` or `1/1 Active`).
   - Ante escrow toggle with unconditional `Starter Decks Protected` guard (`can_wager_card(true) == false`).

3. **Replay (`T1..=T8`)**:
   - Monotonic turn scrubber clamped to `T1..=T8` (stops playback at `T8`).
   - `Hidden Info Redacted` badge always rendered.
   - `Play` / `Pause` transport toggle and `1x` / `2x` / `4x` speed cycle.

## Hierarchy Hygiene

Every spawned parent/child UI entity carries `Node` so zero Bevy `B0004` hierarchy warnings occur.
