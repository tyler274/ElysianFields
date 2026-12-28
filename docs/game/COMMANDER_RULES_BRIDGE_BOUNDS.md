# Commander Rules Bridge Action and Priority Bounds

Pure-integer, zero-Bevy module in
`crates/ef-commander-rules-bridge/src/rules_action_and_priority_bounds.rs`.

## Guarantees

1. **Priority seat rotation (`next_priority_seat_pure`)**:
   - Supports `2..=6` seated players and rejects invalid seat counts or indices.
   - Rotates strictly via `(seat + 1) % seat_count`.
2. **Consecutive auto-pass termination (`step_priority_pass_pure`)**:
   - Mutually exclusive outcomes: `PassToNextSeat`, `ResolveStackTop` (when
     all seats pass with non-empty stack), and `AdvancePhase` (when all seats
     pass with empty stack).
3. **Bounded legal-action index validation (`validate_legal_action_index_pure`)**:
   - Fails closed on empty action lists (`NoLegalActions`) and out-of-range
     indices (`InvalidActionIndex`).
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_priority_rotation_and_autopass_termination`
   - `prove_legal_action_index_bounds_exact`
