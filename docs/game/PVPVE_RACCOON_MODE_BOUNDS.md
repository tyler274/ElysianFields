# PvPvE Raccoon Mode Bounds

Pure-integer loot-pool extraction conservation, betrayal cooldown and stack-cap
bounds, and unconditional starter-deck forfeiture protection for
`ef-pvpve-raccoon-mode`.

## Invariants

- **Extraction pool conservation**: `ExtractionPoolState` enforces
  `extracted + forfeited + remaining == total` across `extract_checked` and
  `forfeit_checked`, failing closed on unconserved input, insufficient
  remaining loot, or `u64` overflow.
- **Starter-deck protection**: `can_forfeit_starter_deck()` is always `false`,
  and `forfeit_checked(amount, true)` unconditionally returns
  `RaccoonBoundsError::StarterDeckProtected`.
- **Betrayal cooldown & stack caps**: `clamp_betrayal_cooldown_pure` clamps to
  `[DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS, MAX_BETRAYAL_COOLDOWN_TURNS (10)]`,
  `clamp_betrayal_stacks_pure` clamps to `0..=MAX_BETRAYAL_STACK_CAP (4)`, and
  `can_trigger_betrayal_pure` enforces minimum turn, vault fragments, zero
  cooldown, and stack headroom.

## Kani Verification

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`RACCOON_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_extraction_pool_conservation_and_starter_protection`
- `kani_betrayal_cooldown_and_stack_bounds`
