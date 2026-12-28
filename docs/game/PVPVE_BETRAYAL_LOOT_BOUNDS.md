# PvPvE Betrayal Window, Extraction Timer & Loot Split Bounds

`ef-roguelike-pvpve::betrayal_extraction_and_loot_split_bounds` provides pure-integer, zero-Bevy, `wasm32`-clean guards for the 4-raider betrayal window FSM, extraction timer conservation, remainder-exact loot splitting, and starter-deck immunity.

## Guarantees

- **Betrayal Window FSM & Timer Conservation**: `BetrayalExtractionState` transitions strictly `LockedCoOp -> BetrayalOpen -> ExtractionActive -> Resolved`, rejects duplicate/out-of-bounds betrayals, clamps timers to `15..=300` s, and preserves `remaining_secs + elapsed_secs == total_timer_secs` across every tick.
- **Exact Loot Split Sum Conservation**: `split_loot_exact_conserved` computes `u128` proportional floor shares and distributes the exact remainder deterministically so `sum(shares) == total_loot` with zero rounding loss, zero duplication, and zero overflow.
- **Starter-Deck & Design Immunity**: `settle_raider_with_starter_immunity` delegates to `settle_raid_seat_outcome` and verifies `starter_decks_count`, `learned_design_mask`, and `banked_materials` never decrease under any outcome.

## Formal Proof Harnesses

- `kani_extraction_timer_conserved_monotonic`: proves monotonic non-increasing countdown and exact `remaining + elapsed == total` conservation.
- `kani_loot_split_exact_sum_and_starter_immunity`: proves exact loot split sum conservation and unconditional starter/design immunity across all outcomes.
