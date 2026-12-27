//! Pure-integer loot-pool extraction conservation
//! (`extracted + forfeited + remaining == total`), betrayal cooldown and stack
//! cap bounds, and unconditional starter-deck forfeiture protection for
//! `ef-pvpve-raccoon-mode`.

use crate::types::{
    DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS, DEFAULT_MIN_BETRAYAL_TURN, DEFAULT_MIN_VAULT_FRAGMENTS,
};

/// Maximum allowed betrayal cooldown duration in turns.
pub const MAX_BETRAYAL_COOLDOWN_TURNS: u32 = 10;

/// Maximum concurrent betrayal stacks permitted in one raid.
pub const MAX_BETRAYAL_STACK_CAP: u8 = 4;

/// Number of unconditional Kani proof harnesses in this module.
pub const RACCOON_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded extraction-pool or betrayal-guard operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaccoonBoundsError {
    /// Pool accounting violated `extracted + forfeited + remaining == total`.
    PoolConservationMismatch {
        /// Sum across extracted, forfeited, and remaining.
        accounted: u128,
        /// Declared pool total.
        total: u64,
    },
    /// Requested transfer exceeded remaining unallocated pool loot.
    InsufficientRemaining {
        /// Requested extraction or forfeiture amount.
        requested: u64,
        /// Current remaining amount.
        remaining: u64,
    },
    /// Starter decks can never be forfeited or wagered away.
    StarterDeckProtected,
    /// Incrementing an accounting counter would overflow `u64::MAX`.
    CounterOverflow,
}

/// Exact loot-pool ledger conserving
/// `extracted + forfeited + remaining == total`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExtractionPoolState {
    /// Original total pool size.
    pub total: u64,
    /// Loot extracted safely by raiders.
    pub extracted: u64,
    /// Loot forfeited (never includes starter-deck items).
    pub forfeited: u64,
    /// Loot still remaining in the active pool.
    pub remaining: u64,
}

impl ExtractionPoolState {
    /// Initializes a conserved extraction pool with all loot remaining.
    #[must_use]
    pub const fn new(total: u64) -> Self {
        Self {
            total,
            extracted: 0,
            forfeited: 0,
            remaining: total,
        }
    }

    /// Returns `true` when `extracted + forfeited + remaining == total`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        (self.extracted as u128) + (self.forfeited as u128) + (self.remaining as u128)
            == (self.total as u128)
    }

    /// Moves `amount` from `remaining` to `extracted`, preserving exact pool
    /// conservation.
    ///
    /// # Errors
    ///
    /// Returns [`RaccoonBoundsError::PoolConservationMismatch`] on unconserved
    /// input, [`RaccoonBoundsError::InsufficientRemaining`] if
    /// `amount > remaining`, or [`RaccoonBoundsError::CounterOverflow`] if
    /// `extracted + amount` would overflow `u64`.
    pub const fn extract_checked(mut self, amount: u64) -> Result<Self, RaccoonBoundsError> {
        if !self.is_conserved() {
            let accounted =
                (self.extracted as u128) + (self.forfeited as u128) + (self.remaining as u128);
            return Err(RaccoonBoundsError::PoolConservationMismatch {
                accounted,
                total: self.total,
            });
        }
        if amount > self.remaining {
            return Err(RaccoonBoundsError::InsufficientRemaining {
                requested: amount,
                remaining: self.remaining,
            });
        }
        let Some(next_extracted) = self.extracted.checked_add(amount) else {
            return Err(RaccoonBoundsError::CounterOverflow);
        };
        self.extracted = next_extracted;
        self.remaining -= amount;
        Ok(self)
    }

    /// Moves `amount` from `remaining` to `forfeited`, blocking starter-deck
    /// forfeiture unconditionally.
    ///
    /// # Errors
    ///
    /// Returns [`RaccoonBoundsError::StarterDeckProtected`] when
    /// `is_starter_deck` is `true`,
    /// [`RaccoonBoundsError::PoolConservationMismatch`] on unconserved input,
    /// [`RaccoonBoundsError::InsufficientRemaining`] if `amount > remaining`,
    /// or [`RaccoonBoundsError::CounterOverflow`] on `u64` overflow.
    pub const fn forfeit_checked(
        mut self,
        amount: u64,
        is_starter_deck: bool,
    ) -> Result<Self, RaccoonBoundsError> {
        if is_starter_deck {
            return Err(RaccoonBoundsError::StarterDeckProtected);
        }
        if !self.is_conserved() {
            let accounted =
                (self.extracted as u128) + (self.forfeited as u128) + (self.remaining as u128);
            return Err(RaccoonBoundsError::PoolConservationMismatch {
                accounted,
                total: self.total,
            });
        }
        if amount > self.remaining {
            return Err(RaccoonBoundsError::InsufficientRemaining {
                requested: amount,
                remaining: self.remaining,
            });
        }
        let Some(next_forfeited) = self.forfeited.checked_add(amount) else {
            return Err(RaccoonBoundsError::CounterOverflow);
        };
        self.forfeited = next_forfeited;
        self.remaining -= amount;
        Ok(self)
    }
}

/// Starter decks are unconditionally protected from forfeiture.
#[must_use]
pub const fn can_forfeit_starter_deck() -> bool {
    false
}

/// Returns `true` only for non-starter items.
#[must_use]
pub const fn can_forfeit_deck_item(is_starter_deck: bool) -> bool {
    !is_starter_deck
}

/// Clamps a betrayal cooldown duration into
/// `[DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS, MAX_BETRAYAL_COOLDOWN_TURNS]`.
#[must_use]
pub const fn clamp_betrayal_cooldown_pure(raw_turns: u32) -> u32 {
    if raw_turns < DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS {
        DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS
    } else if raw_turns > MAX_BETRAYAL_COOLDOWN_TURNS {
        MAX_BETRAYAL_COOLDOWN_TURNS
    } else {
        raw_turns
    }
}

/// Clamps betrayal stack count into `0..=MAX_BETRAYAL_STACK_CAP`.
#[must_use]
pub const fn clamp_betrayal_stacks_pure(raw_stacks: u8) -> u8 {
    if raw_stacks > MAX_BETRAYAL_STACK_CAP {
        MAX_BETRAYAL_STACK_CAP
    } else {
        raw_stacks
    }
}

/// Decrements remaining betrayal cooldown monotonically toward zero.
#[must_use]
pub const fn tick_betrayal_cooldown_pure(cooldown_remaining: u32, elapsed_turns: u32) -> u32 {
    cooldown_remaining.saturating_sub(elapsed_turns)
}

/// Evaluates whether a betrayal attempt satisfies anti-griefing turn, vault,
/// cooldown, and stack-cap guards.
#[must_use]
pub const fn can_trigger_betrayal_pure(
    turn: u32,
    vault_fragments: u64,
    cooldown_remaining: u32,
    current_stacks: u8,
) -> bool {
    turn >= DEFAULT_MIN_BETRAYAL_TURN
        && vault_fragments >= DEFAULT_MIN_VAULT_FRAGMENTS
        && cooldown_remaining == 0
        && current_stacks < MAX_BETRAYAL_STACK_CAP
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_extraction_pool_conservation_and_starter_protection() {
        assert!(!can_forfeit_starter_deck());
        assert!(!can_forfeit_deck_item(true));
        assert!(can_forfeit_deck_item(false));

        let pool = ExtractionPoolState {
            total: kani::any(),
            extracted: kani::any(),
            forfeited: kani::any(),
            remaining: kani::any(),
        };
        let amount: u64 = kani::any();
        let is_starter: bool = kani::any();
        let was_conserved = pool.is_conserved();

        match pool.extract_checked(amount) {
            Ok(next) => {
                assert!(was_conserved);
                assert!(next.is_conserved());
                assert_eq!(next.total, pool.total);
                assert_eq!(next.forfeited, pool.forfeited);
                assert_eq!(next.extracted, pool.extracted + amount);
                assert_eq!(next.remaining, pool.remaining - amount);
            }
            Err(RaccoonBoundsError::PoolConservationMismatch { .. }) => assert!(!was_conserved),
            Err(RaccoonBoundsError::InsufficientRemaining { .. }) => {
                assert!(was_conserved && amount > pool.remaining);
            }
            Err(RaccoonBoundsError::CounterOverflow) => {
                assert!(was_conserved && amount <= pool.remaining);
                assert!(pool.extracted.checked_add(amount).is_none());
            }
            Err(RaccoonBoundsError::StarterDeckProtected) => unreachable!(),
        }

        let forfeit_res = pool.forfeit_checked(amount, is_starter);
        if is_starter {
            assert_eq!(forfeit_res, Err(RaccoonBoundsError::StarterDeckProtected));
        } else if let Ok(next) = forfeit_res {
            assert!(was_conserved);
            assert!(next.is_conserved());
            assert_eq!(next.total, pool.total);
            assert_eq!(next.extracted, pool.extracted);
            assert_eq!(next.forfeited, pool.forfeited + amount);
            assert_eq!(next.remaining, pool.remaining - amount);
        }
    }

    #[kani::proof]
    fn kani_betrayal_cooldown_and_stack_bounds() {
        let raw_cd: u32 = kani::any();
        let elapsed: u32 = kani::any();
        let raw_stacks: u8 = kani::any();
        let turn: u32 = kani::any();
        let vault: u64 = kani::any();

        let clamped_cd = clamp_betrayal_cooldown_pure(raw_cd);
        assert!(clamped_cd >= DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS);
        assert!(clamped_cd <= MAX_BETRAYAL_COOLDOWN_TURNS);
        let ticked = tick_betrayal_cooldown_pure(clamped_cd, elapsed);
        assert!(ticked <= clamped_cd);

        let clamped_stacks = clamp_betrayal_stacks_pure(raw_stacks);
        assert!(clamped_stacks <= MAX_BETRAYAL_STACK_CAP);

        let allowed = can_trigger_betrayal_pure(turn, vault, ticked, clamped_stacks);
        if allowed {
            assert!(turn >= DEFAULT_MIN_BETRAYAL_TURN);
            assert!(vault >= DEFAULT_MIN_VAULT_FRAGMENTS);
            assert_eq!(ticked, 0);
            assert!(clamped_stacks < MAX_BETRAYAL_STACK_CAP);
        }
    }
}
