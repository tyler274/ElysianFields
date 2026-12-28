# `ef-roguelike-ui` Relic-Slot and Choice Bounds

Pure-integer, crate-root `#![forbid(unsafe_code)]`, `wasm32`-clean bounds module at
`crates/ef-roguelike-ui/src/relic_slot_and_choice_bounds.rs`.

## Reused Crate Definitions

- `crate::models::INTEREST_THRESHOLDS` as `MAX_INTEREST_THRESHOLD_COINS` (`50`)

## Guarantees

1. **Relic-Slot Capacity Clamping**: `clamp_max_relic_slots` clamps slot caps into
   `[1, 32]` (default `8`). `RelicSlotState` enforces `0 <= equipped <= max_slots`
   fail-closed on equip and unequip.
2. **Choice Index Validation**: `validate_choice_index` rejects empty choice lists
   and out-of-range indices (`index >= choice_count`).
3. **Run Currency Spend Guard**: `clamp_run_currency` bounds balance to
   `[0, 999_999]`. `spend_currency_checked` and `spend_currency_saturating` enforce
   `balance >= cost` with exact conservation `remaining + cost == balance`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT = 2`):

- `kani_relic_slot_capacity_and_choice_index_bounds`
- `kani_currency_spend_conservation_and_guard`
