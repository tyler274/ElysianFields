# Turn Phase 12-Step FSM, Extra-Turn Cap & Reduced-Motion Clock

Pure-integer, zero-Bevy, `wasm32`-clean CR 500 12-step turn structure FSM and
transition clock helpers in `ef-turn-phase-cinema-ux::phase_transition_and_stop_clock_bounds`.

## Design Invariants

- **Exact 12-step CR 500 turn FSM**: `MtgTurnStep12` models all 12 canonical
  MTG turn steps (`Untap`, `Upkeep`, `Draw`, `Main1`, `BeginningOfCombat`,
  `DeclareAttackers`, `DeclareBlockers`, `CombatDamage`, `EndOfCombat`, `Main2`,
  `EndStep`, `Cleanup`) and projects onto the existing 11-step UI `PhaseRailStep`.
- **Skip-phase safety**: `SkipPhaseFlags` supports skipping any step except
  `Cleanup` (CR 514), guaranteeing every turn terminates in at most 12 hops.
- **LIFO extra-turn stack cap (CR 500.7)**: `enqueue_extra_turn_pure` enforces
  `MAX_EXTRA_TURN_QUEUE = 8` and seat bounds; most recently queued extra turns
  execute first.
- **Reduced-motion zero-delay clock**: `effective_transition_duration_ms_pure`
  returns `0 ms` unconditionally under `reduced_motion == true` and caps standard
  motion at `800 ms`.
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  12-step round-trip/skip termination, LIFO extra-turn ordering/capping, and
  reduced-motion zero-delay bounds.
