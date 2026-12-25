//! Round economy, interest caps, win/loss streaks, XP leveling, and shop tier odds.

use serde::{Deserialize, Serialize};

use crate::error::CurrencyError;

/// Guaranteed base gold paid out at the end of every round.
pub const BASE_ROUND_INCOME: u32 = 5;

/// Default maximum interest gold earned per round (`gold / 10`).
pub const DEFAULT_INTEREST_CAP: u32 = 5;

/// Starting wallet level.
pub const MIN_LEVEL: u8 = 3;

/// Maximum wallet level.
pub const MAX_LEVEL: u8 = 10;

/// Gold cost for a single XP purchase.
pub const XP_COST_GOLD: u32 = 4;

/// Experience granted by a single XP purchase.
pub const XP_PER_PURCHASE: u32 = 4;

/// Tracks consecutive victories or defeats for tiered streak income.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StreakState {
    /// No active win or loss streak.
    #[default]
    Neutral,
    /// Consecutive victories counted since the last defeat.
    WinStreak(u32),
    /// Consecutive defeats counted since the last victory.
    LossStreak(u32),
}

/// Resolution result for a combat round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoundOutcome {
    /// Player won the round.
    Victory,
    /// Player lost the round.
    Defeat,
}

/// Controls whether shop refreshes replace the current offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShopLockState {
    /// Shop refreshes normally when rolled.
    #[default]
    Unlocked,
    /// Current shop offers are preserved across roll requests.
    Locked,
}

/// Economic investment perks selectable during a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvestmentStrategy {
    /// Raises the per-round interest gold cap.
    CompoundDividend { bonus_interest_cap: u32 },
    /// Grants free shop refreshes usable across the plane.
    FreeMarketRefresh { free_rolls_per_plane: u32 },
    /// Expands bench capacity beyond the base slot count.
    ExpandedBench { extra_slots: usize },
    /// Adds bonus gold when transferring funds to a co-op partner.
    CoOpSyndicate { transfer_bonus_gold: u32 },
}

/// Itemized payout returned after settling a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomeBreakdown {
    /// Flat base round income.
    pub base: u32,
    /// Capped interest computed from gold held entering settlement.
    pub interest: u32,
    /// Bonus awarded for the updated win or loss streak.
    pub streak_bonus: u32,
    /// Sum of base, interest, and streak bonus gold credited.
    pub total: u32,
}

/// Per-player economy wallet tracking gold, interest cap, level, XP, streaks, and perks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EconomyWallet {
    /// Current liquid gold balance.
    pub gold: u32,
    /// Maximum interest gold earnable in a single round settlement.
    pub interest_cap: u32,
    /// Experience accumulated toward the next level threshold.
    pub xp: u32,
    /// Current commander deployment level (`3..=10`).
    pub level: u8,
    /// Active win/loss streak state.
    pub streak: StreakState,
    /// Whether the shop is frozen to protect current offers.
    pub shop_locked: ShopLockState,
    /// Remaining free shop refreshes available before spending gold.
    pub free_rolls: u32,
    /// Additional bench slots unlocked by investment strategies.
    pub bench_extra_slots: usize,
}

impl Default for EconomyWallet {
    fn default() -> Self {
        Self::new(0)
    }
}

impl EconomyWallet {
    /// Creates a new level-3 wallet with default interest cap and unlocked shop.
    #[must_use]
    pub fn new(initial_gold: u32) -> Self {
        Self {
            gold: initial_gold,
            interest_cap: DEFAULT_INTEREST_CAP,
            xp: 0,
            level: MIN_LEVEL,
            streak: StreakState::Neutral,
            shop_locked: ShopLockState::Unlocked,
            free_rolls: 0,
            bench_extra_slots: 0,
        }
    }

    /// Maximum number of units this wallet allows deployed simultaneously.
    #[must_use]
    pub fn max_deployed(&self) -> usize {
        usize::from(self.level.clamp(MIN_LEVEL, MAX_LEVEL))
    }

    /// Applies an investment strategy modifier to this wallet.
    ///
    /// Note: [`InvestmentStrategy::CoOpSyndicate`] affects cross-seat transfers and is
    /// tracked by the co-op raid ledger when applied there.
    pub fn apply_investment_strategy(&mut self, strategy: InvestmentStrategy) {
        match strategy {
            InvestmentStrategy::CompoundDividend { bonus_interest_cap } => {
                self.interest_cap = self.interest_cap.saturating_add(bonus_interest_cap);
            }
            InvestmentStrategy::FreeMarketRefresh {
                free_rolls_per_plane,
            } => {
                self.free_rolls = self.free_rolls.saturating_add(free_rolls_per_plane);
            }
            InvestmentStrategy::ExpandedBench { extra_slots } => {
                self.bench_extra_slots = self.bench_extra_slots.saturating_add(extra_slots);
            }
            InvestmentStrategy::CoOpSyndicate { .. } => {}
        }
    }

    /// Updates streak state, computes interest from pre-payout gold, and credits total income.
    pub fn settle_round_income(&mut self, outcome: RoundOutcome) -> IncomeBreakdown {
        self.streak = match (self.streak, outcome) {
            (StreakState::WinStreak(count), RoundOutcome::Victory) => {
                StreakState::WinStreak(count.saturating_add(1))
            }
            (_, RoundOutcome::Victory) => StreakState::WinStreak(1),
            (StreakState::LossStreak(count), RoundOutcome::Defeat) => {
                StreakState::LossStreak(count.saturating_add(1))
            }
            (_, RoundOutcome::Defeat) => StreakState::LossStreak(1),
        };

        let base = BASE_ROUND_INCOME;
        let interest = (self.gold / 10).min(self.interest_cap);
        let streak_bonus = streak_bonus_for(self.streak);
        let total = base.saturating_add(interest).saturating_add(streak_bonus);
        self.gold = self.gold.saturating_add(total);

        IncomeBreakdown {
            base,
            interest,
            streak_bonus,
            total,
        }
    }

    /// Spends 4 gold to gain 4 XP, advancing levels up to `MAX_LEVEL` with XP carryover.
    pub fn buy_xp(&mut self) -> Result<(), CurrencyError> {
        if self.level >= MAX_LEVEL {
            return Err(CurrencyError::MaxLevelReached { level: self.level });
        }
        if self.gold < XP_COST_GOLD {
            return Err(CurrencyError::InsufficientGold {
                required: XP_COST_GOLD,
                available: self.gold,
            });
        }

        self.gold -= XP_COST_GOLD;
        self.xp = self.xp.saturating_add(XP_PER_PURCHASE);

        while let Some(required) = xp_to_next_level(self.level) {
            if self.xp < required {
                break;
            }
            self.xp -= required;
            self.level += 1;
        }
        if self.level >= MAX_LEVEL {
            self.xp = 0;
        }

        Ok(())
    }
}

/// Computes the tiered streak bonus (`0 / 1 / 2 / 3`) for a win or loss streak.
#[must_use]
pub fn streak_bonus_for(streak: StreakState) -> u32 {
    let count = match streak {
        StreakState::Neutral => 0,
        StreakState::WinStreak(n) | StreakState::LossStreak(n) => n,
    };
    match count {
        0..=1 => 0,
        2..=3 => 1,
        4 => 2,
        _ => 3,
    }
}

/// Experience required to advance from `level` to `level + 1`, or `None` at max level.
#[must_use]
pub const fn xp_to_next_level(level: u8) -> Option<u32> {
    match level {
        0..=3 => Some(4),
        4 => Some(8),
        5 => Some(12),
        6 => Some(20),
        7 => Some(28),
        8 => Some(40),
        9 => Some(56),
        _ => None,
    }
}

/// Returns percentage shop odds `[tier_1, tier_2, tier_3, tier_4, tier_5]` for `level`.
///
/// Out-of-range levels are clamped into `3..=10`. Every returned array sums to `100`.
#[must_use]
pub fn level_odds(level: u8) -> [u8; 5] {
    match level.clamp(MIN_LEVEL, MAX_LEVEL) {
        3 => [75, 25, 0, 0, 0],
        4 => [55, 30, 15, 0, 0],
        5 => [45, 33, 20, 2, 0],
        6 => [30, 40, 25, 5, 0],
        7 => [22, 33, 33, 11, 1],
        8 => [18, 25, 32, 20, 5],
        9 => [15, 18, 25, 27, 15],
        10 => [10, 15, 20, 30, 25],
        _ => [75, 25, 0, 0, 0],
    }
}
