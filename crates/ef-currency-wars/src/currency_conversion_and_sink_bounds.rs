//! Pure-integer currency conversion, sink debit conservation, and daily/season
//! reward faucet cap bounds for Currency Wars.
//!
//! Pure-Rust, zero-Bevy, pure integer, `wasm32`-clean, zero floats, zero
//! unordered maps/time/PRNG, pure ASCII, zero new local hash helpers.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Hard maximum balance permitted in any single wallet slot.
pub const MAX_CURRENCY_BALANCE: u64 = 1_000_000_000;
/// Default daily reward faucet ceiling.
pub const MAX_DAILY_FAUCET_CAP: u64 = 5_000;
/// Default seasonal reward faucet ceiling.
pub const MAX_SEASON_FAUCET_CAP: u64 = 150_000;
/// Basis-point scale (`100.00%`).
pub const CONVERSION_BPS_SCALE: u16 = 10_000;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const CURRENCY_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by checked currency conversion, sink debit, or faucet grants.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CurrencyBoundsError {
    #[error("amount must be greater than zero")]
    ZeroAmount,
    #[error("conversion rate denominator must be greater than zero")]
    ZeroConversionRate,
    #[error("insufficient balance: available={available}, required={required}")]
    InsufficientBalance { available: u64, required: u64 },
    #[error("balance cap exceeded: next={next}, max={max}")]
    BalanceCapExceeded { next: u64, max: u64 },
    #[error("daily faucet cap exceeded: attempted={attempted}, remaining={remaining}")]
    DailyFaucetCapExceeded { attempted: u64, remaining: u64 },
    #[error("season faucet cap exceeded: attempted={attempted}, remaining={remaining}")]
    SeasonFaucetCapExceeded { attempted: u64, remaining: u64 },
}

/// Exact conserved outcome of converting `amount_in` source units into target units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyConversionOutcome {
    pub debited_source: u64,
    pub credited_target: u64,
    pub burned_fee: u64,
    pub remainder_kept: u64,
    pub source_after: u64,
    pub target_after: u64,
}

/// Clamps basis-point fee into `0..=10_000`.
#[must_use]
pub const fn clamp_fee_bps_pure(raw_fee_bps: u16) -> u16 {
    if raw_fee_bps > CONVERSION_BPS_SCALE {
        CONVERSION_BPS_SCALE
    } else {
        raw_fee_bps
    }
}

/// Converts source units into target units at rate `units_per_target : 1`,
/// keeping any indivisible remainder in the source wallet (zero rounding loss)
/// and tracking any burned fee explicitly.
pub const fn convert_currency_exact_pure(
    source_balance: u64,
    target_balance: u64,
    amount_in: u64,
    units_per_target: u64,
    raw_fee_bps: u16,
) -> Result<CurrencyConversionOutcome, CurrencyBoundsError> {
    if amount_in == 0 {
        return Err(CurrencyBoundsError::ZeroAmount);
    }
    if units_per_target == 0 {
        return Err(CurrencyBoundsError::ZeroConversionRate);
    }
    if amount_in > source_balance {
        return Err(CurrencyBoundsError::InsufficientBalance {
            available: source_balance,
            required: amount_in,
        });
    }

    let gross_target = amount_in / units_per_target;
    let remainder_kept = amount_in % units_per_target;
    let debited_source = amount_in - remainder_kept;
    let fee_bps = clamp_fee_bps_pure(raw_fee_bps);
    let burned_fee =
        ((gross_target as u128) * (fee_bps as u128) / (CONVERSION_BPS_SCALE as u128)) as u64;
    let credited_target = gross_target - burned_fee;
    let source_after = source_balance - debited_source;

    let Some(target_after) = target_balance.checked_add(credited_target) else {
        return Err(CurrencyBoundsError::BalanceCapExceeded {
            next: u64::MAX,
            max: MAX_CURRENCY_BALANCE,
        });
    };
    if target_after > MAX_CURRENCY_BALANCE {
        return Err(CurrencyBoundsError::BalanceCapExceeded {
            next: target_after,
            max: MAX_CURRENCY_BALANCE,
        });
    }

    Ok(CurrencyConversionOutcome {
        debited_source,
        credited_target,
        burned_fee,
        remainder_kept,
        source_after,
        target_after,
    })
}

/// Strictly non-negative currency sink debit (`None` on insufficient funds).
#[must_use]
pub const fn spend_sink_pure(balance: u64, cost: u64) -> Option<u64> {
    balance.checked_sub(cost)
}

/// Tracked faucet allowance state enforcing both daily and seasonal ceilings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaucetAllowanceState {
    pub balance: u64,
    pub daily_minted: u64,
    pub season_minted: u64,
    pub daily_cap: u64,
    pub season_cap: u64,
}

impl Default for FaucetAllowanceState {
    fn default() -> Self {
        Self {
            balance: 0,
            daily_minted: 0,
            season_minted: 0,
            daily_cap: MAX_DAILY_FAUCET_CAP,
            season_cap: MAX_SEASON_FAUCET_CAP,
        }
    }
}

impl FaucetAllowanceState {
    /// Resets the daily faucet counter at UTC rollover while keeping season totals.
    pub const fn reset_daily(&mut self) {
        self.daily_minted = 0;
    }
}

/// Grants `amount` from a reward faucet iff daily, season, and balance caps all hold.
pub const fn grant_faucet_reward_pure(
    state: FaucetAllowanceState,
    amount: u64,
) -> Result<FaucetAllowanceState, CurrencyBoundsError> {
    if amount == 0 {
        return Err(CurrencyBoundsError::ZeroAmount);
    }

    let daily_rem = state.daily_cap.saturating_sub(state.daily_minted);
    let Some(next_daily) = state.daily_minted.checked_add(amount) else {
        return Err(CurrencyBoundsError::DailyFaucetCapExceeded {
            attempted: amount,
            remaining: daily_rem,
        });
    };
    if next_daily > state.daily_cap {
        return Err(CurrencyBoundsError::DailyFaucetCapExceeded {
            attempted: amount,
            remaining: daily_rem,
        });
    }

    let season_rem = state.season_cap.saturating_sub(state.season_minted);
    let Some(next_season) = state.season_minted.checked_add(amount) else {
        return Err(CurrencyBoundsError::SeasonFaucetCapExceeded {
            attempted: amount,
            remaining: season_rem,
        });
    };
    if next_season > state.season_cap {
        return Err(CurrencyBoundsError::SeasonFaucetCapExceeded {
            attempted: amount,
            remaining: season_rem,
        });
    }

    let Some(next_balance) = state.balance.checked_add(amount) else {
        return Err(CurrencyBoundsError::BalanceCapExceeded {
            next: u64::MAX,
            max: MAX_CURRENCY_BALANCE,
        });
    };
    if next_balance > MAX_CURRENCY_BALANCE {
        return Err(CurrencyBoundsError::BalanceCapExceeded {
            next: next_balance,
            max: MAX_CURRENCY_BALANCE,
        });
    }

    Ok(FaucetAllowanceState {
        balance: next_balance,
        daily_minted: next_daily,
        season_minted: next_season,
        daily_cap: state.daily_cap,
        season_cap: state.season_cap,
    })
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves exact source/target/remainder/fee conservation and non-negative
    /// sink debits across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_currency_conversion_and_sink_conservation() {
        let src: u64 = kani::any();
        let dst: u64 = kani::any();
        let amount: u64 = kani::any();
        let rate: u64 = kani::any();
        let fee_bps: u16 = kani::any();

        if let Ok(out) = convert_currency_exact_pure(src, dst, amount, rate, fee_bps) {
            assert!(rate > 0);
            assert!(out.debited_source + out.remainder_kept == amount);
            assert!(out.source_after + out.debited_source == src);
            assert!(out.credited_target + out.burned_fee == amount / rate);
            assert!(out.target_after == dst + out.credited_target);
            assert!(out.target_after <= MAX_CURRENCY_BALANCE);
        }

        match spend_sink_pure(src, amount) {
            Some(rem) => {
                assert!(amount <= src);
                assert!(rem + amount == src);
            }
            None => assert!(amount > src),
        }
    }

    /// Proves daily, seasonal, and balance caps fail closed with exact
    /// additive accounting across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_faucet_daily_and_season_caps_fail_closed() {
        let state = FaucetAllowanceState {
            balance: kani::any(),
            daily_minted: kani::any(),
            season_minted: kani::any(),
            daily_cap: kani::any(),
            season_cap: kani::any(),
        };
        let amount: u64 = kani::any();

        if let Ok(next) = grant_faucet_reward_pure(state, amount) {
            assert!(amount > 0);
            assert!(next.daily_minted <= state.daily_cap);
            assert!(next.season_minted <= state.season_cap);
            assert!(next.balance <= MAX_CURRENCY_BALANCE);
            assert!(next.balance == state.balance + amount);
            assert!(next.daily_minted == state.daily_minted + amount);
            assert!(next.season_minted == state.season_minted + amount);
        }
    }
}
