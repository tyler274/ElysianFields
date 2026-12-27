//! Economy progression, gold interest tiers, win/loss streaks, XP leveling, and shop odds.
//!
//! Pure integer arithmetic - zero floating-point values anywhere.

use serde::{Deserialize, Serialize};

use crate::error::MarketError;

/// Starting economy level for each seat.
pub const MIN_LEVEL: u8 = 3;

/// Maximum deployable economy level.
pub const MAX_LEVEL: u8 = 10;

/// Guaranteed flat base gold income paid at round settlement.
pub const BASE_ROUND_INCOME: u64 = 5;

/// Default maximum interest earned per round (`gold / 10` capped at `5`).
pub const DEFAULT_INTEREST_CAP: u64 = 5;

/// Gold held required per `+1` interest tier.
pub const INTEREST_DIVISOR: u64 = 10;

/// Gold cost of a paid shop refresh.
pub const ROLL_COST_GOLD: u64 = 2;

/// Gold cost of a single XP purchase.
pub const XP_COST_GOLD: u64 = 4;

/// Experience gained per XP purchase.
pub const XP_PER_PURCHASE: u32 = 4;

/// Descriptor for a single gold interest tier (`[min_gold, max_gold_inclusive]` -> `+interest`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterestTier {
    /// Minimum gold held entering settlement to qualify for this tier.
    pub min_gold: u64,
    /// Upper inclusive gold bound (`None` for the top capped tier).
    pub max_gold_inclusive: Option<u64>,
    /// Interest gold granted at this tier.
    pub interest_gold: u64,
}

/// Resolution result of a combat round for streak accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoundOutcome {
    /// Seat won the round.
    Victory,
    /// Seat lost the round.
    Defeat,
}

/// Tracks consecutive wins or losses for bonus round income.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StreakState {
    /// No active streak.
    #[default]
    Neutral,
    /// Consecutive victories.
    WinStreak(u32),
    /// Consecutive defeats.
    LossStreak(u32),
}

impl StreakState {
    /// Advances the streak based on `outcome`.
    #[must_use]
    pub const fn advance(self, outcome: RoundOutcome) -> Self {
        match (self, outcome) {
            (Self::WinStreak(n), RoundOutcome::Victory) => Self::WinStreak(n.saturating_add(1)),
            (_, RoundOutcome::Victory) => Self::WinStreak(1),
            (Self::LossStreak(n), RoundOutcome::Defeat) => Self::LossStreak(n.saturating_add(1)),
            (_, RoundOutcome::Defeat) => Self::LossStreak(1),
        }
    }
}

/// Itemized round income breakdown returned during settlement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomeBreakdown {
    /// Guaranteed flat base gold.
    pub base: u64,
    /// Interest gold computed from pre-payout wallet gold (`min(gold / 10, interest_cap)`).
    pub interest: u64,
    /// Tiered bonus earned from the updated win/loss streak.
    pub streak_bonus: u64,
    /// Exact sum `base + interest + streak_bonus`.
    pub total: u64,
    /// Qualifying interest tier index (`0..=interest_cap`).
    pub interest_tier: u64,
}

/// Per-seat economic progression state (balances live strictly inside [`crate::GoldLedger`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerEconomy {
    /// Commander deployment level (`3..=10`).
    pub level: u8,
    /// Accumulated XP toward the next level.
    pub xp: u32,
    /// Maximum interest gold earnable per round.
    pub interest_cap: u64,
    /// Active win/loss streak state.
    pub streak: StreakState,
    /// When `true`, shop refreshes preserve the current offers and charge nothing.
    pub shop_locked: bool,
    /// Remaining free shop refreshes usable before spending gold.
    pub free_rolls: u32,
    /// Extra bench slots unlocked by upgrades.
    pub bench_extra_slots: usize,
}

impl Default for PlayerEconomy {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerEconomy {
    /// Creates a new level-3 economy state with default interest cap.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            level: MIN_LEVEL,
            xp: 0,
            interest_cap: DEFAULT_INTEREST_CAP,
            streak: StreakState::Neutral,
            shop_locked: false,
            free_rolls: 0,
            bench_extra_slots: 0,
        }
    }

    /// Maximum number of units this seat may actively deploy (`OnField + OffField`).
    #[must_use]
    pub fn max_deployed(&self) -> usize {
        usize::from(self.level.clamp(MIN_LEVEL, MAX_LEVEL))
    }

    /// Raises the per-round interest cap cleanly using saturating integer addition.
    pub fn raise_interest_cap(&mut self, bonus: u64) {
        self.interest_cap = self.interest_cap.saturating_add(bonus);
    }

    /// Computes round income breakdown from pre-payout `wallet_gold` and advances streak.
    pub fn compute_and_advance_income(
        &mut self,
        wallet_gold: u64,
        outcome: RoundOutcome,
    ) -> IncomeBreakdown {
        self.streak = self.streak.advance(outcome);
        let base = BASE_ROUND_INCOME;
        let interest = interest_for_gold(wallet_gold, self.interest_cap);
        let streak_bonus = streak_bonus_for(self.streak);
        let total = base.saturating_add(interest).saturating_add(streak_bonus);
        IncomeBreakdown {
            base,
            interest,
            streak_bonus,
            total,
            interest_tier: interest,
        }
    }

    /// Checks whether XP may still be purchased.
    pub fn ensure_can_buy_xp(&self) -> Result<(), MarketError> {
        if self.level >= MAX_LEVEL {
            return Err(MarketError::MaxLevelReached { level: self.level });
        }
        Ok(())
    }

    /// Applies [`XP_PER_PURCHASE`] and performs level-up carryovers up to [`MAX_LEVEL`].
    pub fn apply_xp_purchase(&mut self) -> Result<u8, MarketError> {
        self.ensure_can_buy_xp()?;
        self.xp = self.xp.saturating_add(XP_PER_PURCHASE);
        while let Some(needed) = xp_to_next_level(self.level) {
            if self.xp < needed {
                break;
            }
            self.xp -= needed;
            self.level += 1;
        }
        if self.level >= MAX_LEVEL {
            self.xp = 0;
        }
        Ok(self.level)
    }
}

/// Returns interest gold earned for holding `gold`: `+1` per `10` gold, capped at `cap`.
#[must_use]
pub const fn interest_for_gold(gold: u64, cap: u64) -> u64 {
    let raw = gold / INTEREST_DIVISOR;
    if raw < cap { raw } else { cap }
}

/// Upper bound guarding [`interest_tier_table`] against unbounded allocation on extreme caps.
const MAX_INTEREST_TIER_TABLE_CAP: u64 = 10_000;

/// Returns the explicit interest tier ladder from `0` up to `cap`.
///
/// Caps above `10_000` are clamped to keep memory allocation bounded.
#[must_use]
pub fn interest_tier_table(cap: u64) -> Vec<InterestTier> {
    let effective_cap = cap.min(MAX_INTEREST_TIER_TABLE_CAP);
    let mut tiers = Vec::with_capacity((effective_cap as usize).saturating_add(1));
    for tier in 0..=effective_cap {
        let min_gold = tier.saturating_mul(INTEREST_DIVISOR);
        let max_gold_inclusive = if tier == effective_cap {
            None
        } else {
            Some(min_gold.saturating_add(INTEREST_DIVISOR - 1))
        };
        tiers.push(InterestTier {
            min_gold,
            max_gold_inclusive,
            interest_gold: tier,
        });
    }
    tiers
}

/// Returns the tiered streak bonus (`0 / 1 / 2 / 3`) for a win or loss streak.
#[must_use]
pub const fn streak_bonus_for(streak: StreakState) -> u64 {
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

/// Experience required to advance from `level` to `level + 1`, or `None` at [`MAX_LEVEL`].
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

/// Returns percentage shop roll odds `[tier_1, tier_2, tier_3, tier_4, tier_5]` for `level`.
///
/// Out-of-range levels clamp cleanly into `3..=10`. Every returned array sums strictly to `100`.
#[must_use]
pub const fn level_odds(level: u8) -> [u8; 5] {
    let clamped = if level < MIN_LEVEL {
        MIN_LEVEL
    } else if level > MAX_LEVEL {
        MAX_LEVEL
    } else {
        level
    };
    match clamped {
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

/// Maps a uniform roll in `0..=99` to a shop cost tier in `1..=5` using `odds`.
#[must_use]
pub const fn pick_cost_tier(roll_0_to_99: u8, odds: [u8; 5]) -> u8 {
    let mut cumulative = 0u8;
    let mut idx = 0usize;
    while idx < 5 {
        cumulative = cumulative.saturating_add(odds[idx]);
        if roll_0_to_99 < cumulative {
            return (idx as u8) + 1;
        }
        idx += 1;
    }
    5
}
