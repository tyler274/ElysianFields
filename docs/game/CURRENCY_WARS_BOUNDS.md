# Currency Wars Conversion, Sink & Faucet Cap Bounds

Module: `crates/ef-currency-wars/src/currency_conversion_and_sink_bounds.rs`
Tests: `crates/ef-currency-wars/tests/currency_conversion_and_sink_bounds_tests.rs`

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean economy
guards with zero new local hash helpers.

## Invariants

1. **Currency Conversion & Sink Conservation**:
   - `convert_currency_exact_pure` keeps indivisible remainders in the source
     wallet (zero rounding loss), tracks burned fees explicitly in basis points
     (`0..=10_000`), and rejects zero amounts, zero denominators, overdrafts,
     and balance-cap overflows.
   - `spend_sink_pure` uses checked subtraction (zero negative balances).
2. **Daily & Season Reward Faucet Bounds**:
   - `grant_faucet_reward_pure` enforces daily, seasonal, and balance ceilings
     simultaneously, failing closed on any overflow or cap breach.
   - `FaucetAllowanceState::reset_daily` clears only `daily_minted`.

## Kani Harnesses

Two unconditional zero-escape `#[cfg(kani)]` harnesses
(`CURRENCY_BOUNDS_KANI_HARNESS_COUNT == 2`):

1. `verify_currency_conversion_and_sink_conservation`
2. `verify_faucet_daily_and_season_caps_fail_closed`
