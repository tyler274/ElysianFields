//! Pure-integer relic-slot capacity clamping, choice-index bounds validation, and
//! safe run-currency spend checks for `ef-roguelike-ui`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::models::INTEREST_THRESHOLDS`.

use thiserror::Error;

use crate::models::INTEREST_THRESHOLDS;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const ROGUELIKE_UI_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed relic-slot capacity.
pub const MIN_RELIC_SLOTS: u32 = 1;
/// Default maximum relic-slot capacity.
pub const DEFAULT_MAX_RELIC_SLOTS: u32 = 8;
/// Hard upper bound on relic-slot capacity.
pub const MAX_RELIC_SLOTS: u32 = 32;

/// Hard upper bound on clamped run currency balance.
pub const MAX_RUN_CURRENCY: u64 = 999_999;
/// Highest interest breakpoint coin threshold reused from `crate::models`.
pub const MAX_INTEREST_THRESHOLD_COINS: u32 = INTEREST_THRESHOLDS[INTEREST_THRESHOLDS.len() - 1];

/// Fail-closed validation errors for relic slots, choice menus, and run currency spending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RoguelikeUiBoundsError {
    #[error("relic slots full ({equipped}/{max_slots})")]
    RelicSlotsFull { equipped: u32, max_slots: u32 },
    #[error("cannot unequip relic when zero relics are equipped")]
    NoRelicToUnequip,
    #[error("choice list is empty")]
    EmptyChoiceList,
    #[error("choice index {index} out of bounds for {choice_count} choices")]
    ChoiceIndexOutOfBounds { index: usize, choice_count: usize },
    #[error("insufficient run currency: balance={balance}, cost={cost}")]
    InsufficientCurrency { balance: u64, cost: u64 },
}

/// Bounded relic-slot equipment state (`0 <= equipped <= max_slots`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelicSlotState {
    pub equipped: u32,
    pub max_slots: u32,
}

impl Default for RelicSlotState {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_RELIC_SLOTS)
    }
}

impl RelicSlotState {
    /// Creates an empty relic-slot state with clamped capacity.
    #[must_use]
    pub const fn new(requested_max_slots: u32) -> Self {
        Self {
            equipped: 0,
            max_slots: clamp_max_relic_slots(requested_max_slots),
        }
    }

    /// Equips one relic, failing closed when slots are full.
    pub const fn equip_one(self) -> Result<Self, RoguelikeUiBoundsError> {
        let cap = clamp_max_relic_slots(self.max_slots);
        if self.equipped >= cap {
            return Err(RoguelikeUiBoundsError::RelicSlotsFull {
                equipped: self.equipped.saturating_add(1),
                max_slots: cap,
            });
        }
        Ok(Self {
            equipped: self.equipped + 1,
            max_slots: cap,
        })
    }

    /// Unequips one relic, failing closed when empty.
    pub const fn unequip_one(self) -> Result<Self, RoguelikeUiBoundsError> {
        if self.equipped == 0 {
            return Err(RoguelikeUiBoundsError::NoRelicToUnequip);
        }
        Ok(Self {
            equipped: self.equipped - 1,
            max_slots: clamp_max_relic_slots(self.max_slots),
        })
    }
}

/// Pure `const fn` clamp for `u32`.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `u64`.
#[must_use]
pub const fn clamp_u64(value: u64, lo: u64, hi: u64) -> u64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps relic-slot capacity into `[MIN_RELIC_SLOTS, MAX_RELIC_SLOTS]`.
#[must_use]
pub const fn clamp_max_relic_slots(requested: u32) -> u32 {
    clamp_u32(requested, MIN_RELIC_SLOTS, MAX_RELIC_SLOTS)
}

/// Clamps equipped relic count into `[0, clamp_max_relic_slots(requested_max)]`.
#[must_use]
pub const fn clamp_equipped_relics(equipped: u32, requested_max: u32) -> u32 {
    clamp_u32(equipped, 0, clamp_max_relic_slots(requested_max))
}

/// Validates a choice menu index fail-closed (`0 <= index < choice_count`).
pub const fn validate_choice_index(
    index: usize,
    choice_count: usize,
) -> Result<usize, RoguelikeUiBoundsError> {
    if choice_count == 0 {
        return Err(RoguelikeUiBoundsError::EmptyChoiceList);
    }
    if index >= choice_count {
        return Err(RoguelikeUiBoundsError::ChoiceIndexOutOfBounds {
            index,
            choice_count,
        });
    }
    Ok(index)
}

/// Clamps run currency into `[0, MAX_RUN_CURRENCY]`.
#[must_use]
pub const fn clamp_run_currency(balance: u64) -> u64 {
    clamp_u64(balance, 0, MAX_RUN_CURRENCY)
}

/// Checked currency spend enforcing `balance >= cost` with exact conservation `remaining + cost == balance`.
pub const fn spend_currency_checked(
    balance: u64,
    cost: u64,
) -> Result<u64, RoguelikeUiBoundsError> {
    if balance < cost {
        return Err(RoguelikeUiBoundsError::InsufficientCurrency { balance, cost });
    }
    Ok(balance - cost)
}

/// Atomic non-underflowing currency spend returning `(new_balance, paid)`.
#[must_use]
pub const fn spend_currency_saturating(balance: u64, cost: u64) -> (u64, bool) {
    if balance >= cost {
        (balance - cost, true)
    } else {
        (balance, false)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_relic_slot_capacity_and_choice_index_bounds() {
        let raw_max: u32 = kani::any();
        let raw_equipped: u32 = kani::any();
        let idx: usize = kani::any();
        let count: usize = kani::any();

        let eff_max = clamp_max_relic_slots(raw_max);
        assert!(eff_max >= MIN_RELIC_SLOTS && eff_max <= MAX_RELIC_SLOTS);
        assert!(clamp_max_relic_slots(eff_max) == eff_max);

        let equipped = clamp_equipped_relics(raw_equipped, raw_max);
        assert!(equipped <= eff_max);
        let state = RelicSlotState {
            equipped,
            max_slots: eff_max,
        };

        match state.equip_one() {
            Ok(next) => {
                assert!(equipped < eff_max);
                assert!(next.equipped == equipped + 1 && next.equipped <= eff_max);
            }
            Err(RoguelikeUiBoundsError::RelicSlotsFull { .. }) => {
                assert!(equipped == eff_max);
            }
            Err(_) => unreachable!(),
        }

        match state.unequip_one() {
            Ok(next) => {
                assert!(equipped > 0 && next.equipped == equipped - 1);
            }
            Err(RoguelikeUiBoundsError::NoRelicToUnequip) => {
                assert!(equipped == 0);
            }
            Err(_) => unreachable!(),
        }

        match validate_choice_index(idx, count) {
            Ok(valid) => {
                assert!(count > 0 && idx < count && valid == idx);
            }
            Err(RoguelikeUiBoundsError::EmptyChoiceList) => {
                assert!(count == 0);
            }
            Err(RoguelikeUiBoundsError::ChoiceIndexOutOfBounds {
                index,
                choice_count,
            }) => {
                assert!(count > 0 && idx >= count);
                assert!(index == idx && choice_count == count);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_currency_spend_conservation_and_guard() {
        let balance: u64 = kani::any();
        let cost: u64 = kani::any();

        let clamped = clamp_run_currency(balance);
        assert!(clamped <= MAX_RUN_CURRENCY);
        assert!(clamp_run_currency(clamped) == clamped);

        match spend_currency_checked(balance, cost) {
            Ok(remaining) => {
                assert!(balance >= cost);
                assert!(remaining + cost == balance);
                assert!(remaining <= balance);
            }
            Err(RoguelikeUiBoundsError::InsufficientCurrency {
                balance: err_bal,
                cost: err_cost,
            }) => {
                assert!(balance < cost);
                assert!(err_bal == balance && err_cost == cost);
            }
            Err(_) => unreachable!(),
        }

        let (sat_rem, paid) = spend_currency_saturating(balance, cost);
        if paid {
            assert!(balance >= cost && sat_rem + cost == balance);
        } else {
            assert!(balance < cost && sat_rem == balance);
        }
    }
}
