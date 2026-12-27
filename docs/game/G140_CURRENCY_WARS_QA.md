# G140.248: `ef-currency-wars` QA Verification

## Scope
Integration QA suite in `crates/ef-currency-wars/tests/g140_currency_wars_qa_tests.rs` exercising the public API of `ef-currency-wars` with zero source edits and zero new dependencies.

## Verified Invariants
- **Exact Currency Conversion and Sink Conservation**:
  - `clamp_fee_bps_pure` clamps fee rates into `0..=CONVERSION_BPS_SCALE` (`10_000`).
  - `convert_currency_exact_pure` fails closed on zero amount, zero rate, insufficient balance, and `MAX_CURRENCY_BALANCE` overflow, and preserves exact `debited_source + remainder_kept == amount_in`, `source_after + debited_source == source_balance`, and `credited_target + burned_fee == amount_in / units_per_target` including at `u64::MAX`.
  - `spend_sink_pure` prevents underflow (`None` when `cost > balance`).
- **Daily, Seasonal, and Balance Faucet Caps**:
  - `grant_faucet_reward_pure` rejects zero grants, enforces `daily_cap`, `season_cap`, and `MAX_CURRENCY_BALANCE` fail-closed, and preserves `season_minted` across `reset_daily()`.
- **Wallet Economy, Interest Caps, and Shop Odds**:
  - `level_odds` sums to `100` across all `0..=255` inputs.
  - `EconomyWallet::settle_round_income` caps interest at `interest_cap`, applies tiered streak bonuses, and `buy_xp` enforces both `MAX_LEVEL` and `XP_COST_GOLD`.
