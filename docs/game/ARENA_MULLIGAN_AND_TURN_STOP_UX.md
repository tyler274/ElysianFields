# Arena London Mulligan, Bo3 Sideboard & Turn-Stop UX (`ef-arena-ux`)

Module: `crates/ef-arena-ux/src/mulligan_and_turn_stop_ux.rs`
Tests: `crates/ef-arena-ux/tests/mulligan_and_turn_stop_ux_tests.rs`

Pure-integer, zero-Bevy (default features `[]`), `#![forbid(unsafe_code)]`,
`wasm32`-clean UX guards reusing `priority_stops::{ControlMode, PriorityStopConfig}`
and `ef_mtg_rules::StepOrPhase`.

## Invariants

1. **London Mulligan Conservation (`CR 103.5`)**:
   - `mulligan_count` bounded to `0..=7`.
   - `kept_hand + bottomed_cards == drawn_hand` and
     `kept_hand + remaining_library == deck_total`.
   - `apply_london_mulligan_partition` rejects duplicates and bottom cards not
     present in the drawn hand.
2. **Bo3 Sideboard Pool Preservation (`60+` main / `<=15` side / `75` total)**:
   - `apply_bo3_swap_pure` enforces exact total conservation with zero
     underflow/overflow, `maindeck >= 60`, and `sideboard <= 15`.
   - `Bo3DecklistPool::swap_cards` verifies card presence before committing any
     swap.
3. **Per-Phase Turn-Stop Override Precedence**:
   - `FullControl` -> `PauseFullControl`
   - Explicit configured stop -> `PauseExplicitStop` (overrides auto-pass)
   - `legal_action_count > 0` -> `PauseLegalActionAvailable`
   - `AutoPass` only when no full control, no stop, and zero legal actions.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`MULLIGAN_TURN_STOP_KANI_HARNESS_COUNT == 2`):

1. `verify_london_mulligan_and_bo3_conservation`
2. `verify_turn_stop_override_precedence`
