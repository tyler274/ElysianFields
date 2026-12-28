# G140 Currency Wars Market Audit

## Scope

Audited `crates/ef-currency-wars-market/src/` (`lib.rs`, `auction.rs`, `economy.rs`, `error.rs`, `ledger.rs`, `market.rs`, `market_order_book_and_fee_bounds.rs`, `report.rs`, `roster.rs`) for integer safety, conservation/escrow atomicity, deserialization tamper resistance, zero panics/floats, `#![forbid(unsafe_code)]`, intact Kani harnesses, and pure-ASCII clean-room compliance.

No edits were made to `Cargo.toml`, `Cargo.lock`, `market_order_book_and_fee_bounds.rs`, or its two zero-escape `#[cfg(kani)]` harnesses.

## Findings and Fixes

1. **Unbounded allocation in `economy::interest_tier_table` (`src/economy.rs`)**
   - Passing an extreme `cap` (such as `u64::MAX`) caused unbounded `Vec::with_capacity` allocation and iteration.
   - Added private `MAX_INTEREST_TIER_TABLE_CAP = 10_000` and clamped `effective_cap` before allocating and iterating.

2. **Tampered `burn_bps` underflow and dropped auction on error (`src/auction.rs`, `src/market.rs`)**
   - If a deserialized `BlindAuction` carried `burn_bps > 10_000`, `split_burn_amount` could exceed `highest_bid`, causing `highest_bid - burned_amount` to underflow/panic in `BlindAuction::settle`, and `CurrencyWarsMarket::settle_auction` dropped `active_auction` before returning the error.
   - Clamped `burn_bps` inside `split_burn_amount`, added an upfront `burn_bps <= BPS_DENOMINATOR` validation in both `BlindAuction::settle` and `CurrencyWarsMarket::settle_auction` (prior to taking `active_auction` or mutating `ledger`), and switched `settled_to_bank` to `saturating_sub`.

3. **Unchecked equipment bonus summation (`src/roster.rs`)**
   - `RosterUnit::recompute_stats` used `Iterator::sum()` on `u32` for `attack_bonus` and `hp_bonus`, which could panic on overflow in debug builds or wrap in release builds on extreme deserialized/custom items.
   - Switched both sums to `.fold(0u32, |acc, i| acc.saturating_add(...))`.

4. **Non-atomic `roll_shop` fee/free-roll deduction on empty pool (`src/market.rs`, `src/roster.rs`)**
   - `CurrencyWarsMarket::roll_shop` decremented `free_rolls` or charged `ROLL_COST_GOLD` before calling `PlayerBoard::roll_offers`, losing the roll or gold if a deserialized pool was empty.
   - Added `SharedUnitPool::is_empty()` and guarded `roll_shop` before mutating `free_rolls` or charging gold.

5. **Pure-ASCII doc-comment hygiene (`src/lib.rs`, `src/auction.rs`, `src/economy.rs`, `src/market.rs`, `src/report.rs`, `src/roster.rs`)**
   - Replaced all 22 non-ASCII glyphs in doc comments (star, multiplication sign, and em dash) with pure ASCII (`*`, `x`, `-`).

## Clean-Room & Safety Checklist

- `#![forbid(unsafe_code)]` present at crate root (`src/lib.rs`) and in `tests/g140_currency_wars_market_audit_tests.rs`.
- Zero `.unwrap()`, `.expect()`, `panic!`, `unsafe`, `kani::assume`, or floating-point arithmetic in `src/`.
- Both zero-escape `#[cfg(kani)]` harnesses in `src/market_order_book_and_fee_bounds.rs` remain intact and unmodified.
- Pure integer conservation invariant `wallets + bank + burned + escrow == total_minted` verified across ledger mutations and regression tests.

## Regression Tests

Added `crates/ef-currency-wars-market/tests/g140_currency_wars_market_audit_tests.rs`:
- `interest_tier_table_clamps_extreme_cap_without_oom`
- `split_burn_amount_clamps_bps_and_tampered_auction_settle_fails_closed`
- `recompute_stats_saturates_equipment_bonuses_without_overflow`
- `roll_shop_on_empty_deserialized_pool_preserves_gold_and_free_rolls`
