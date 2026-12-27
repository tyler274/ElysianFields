# AI Playtest Invariants Soak

Module: `crates/ef-commander-ai-playtest/src/playtest_invariants_soak.rs`
Tests: `crates/ef-commander-ai-playtest/tests/playtest_invariants_soak_tests.rs`

## Verified Invariants

1. **Bounded Auto-Pass Termination**: `step_autopass_cycle_passes` bounds
   consecutive passes strictly to `POD_SEAT_COUNT` (`4`) and resolves the cycle
   immediately on the fourth consecutive pass. Exercised across rotated 4-seat
   `PriorityPassResolver` tables with turn resets and stack interrupts.
2. **Decklist Privacy Redaction**: verifies `decklist_projection_mask` exposes
   zero hidden decklist cards and zero validation diagnostics to non-owners
   whenever `decklists_visible == false` (`hidden_decklist_leaks == 0`).
3. **Starter & Learned-Design Retention**: `should_forfeit_asset` permits
   forfeiture strictly for pending raid-satchel materials on defeat; starter
   decks and permanent learned gem designs stay unloseable across all soak
   matches (`starter_losses == 0`, `learned_design_losses == 0`).

## Formal Coverage (zero assumption escapes)

- `prove_autopass_consecutive_passes_bounded_four`
- `prove_soak_starter_and_design_loss_always_zero`
