# Bo3 Sideboard Timer Auto-Lock, Companion Check & Swap Audit

Pure-integer, zero-Bevy, `wasm32`-clean Best-of-3 sideboarding audit helpers in
`ef-sideboard-bo3-ux::bo3_match_timer_and_swap_audit`.

## Design Invariants

- **Bounded 120s countdown timer**: `SideboardTimerAuditState` enforces
  `1..=SIDEBOARD_TIMER_SECS` (`120s` / `120_000 ms`). `tick_sideboard_timer_pure`
  decrements monotonically with saturating subtraction and transitions
  unconditionally to `AutoLockedTimeout` at `0`. Both manual and timeout locks
  are idempotent and permanently disallow edits for the current window.
- **Exact mainboard/sideboard conservation**: `apply_bo3_swap_in_pure`,
  `apply_bo3_swap_out_pure`, and `apply_bo3_swap_pair_pure` fail closed unless
  `main >= 60`, `side <= 15`, and `main + side == registered_total` with zero
  integer overflow or underflow.
- **Post-sideboard Companion legality**: `audit_post_sideboard_deck` reuses
  `check_companion` (CR 702.139) and emits `PostSideboardVerdict::RevertOnTimeout`
  whenever a timer auto-locks on an illegal or non-conserved decklist.
- **Deterministic digests**: Reuses `ef_core::digest::fnv1a_64` via
  `crate::digest::fnv1a_64` with zero duplicate local hash helpers.
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  timer bounding/monotonicity/auto-lock idempotence and Bo3 swap count
  conservation across all inputs.
