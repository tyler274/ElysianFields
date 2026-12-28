//! Pure-integer bounty pool conservation, monotonic truce cooldown countdown,
//! and fail-closed self-betrayal / expired-truce guards.
//!
//! Zero Bevy, zero floats, zero unordered maps, zero wall-clock calls, zero RNG,
//! zero local hash helpers, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const BETRAYAL_BOUNTY_KANI_HARNESS_COUNT: usize = 2;

/// Maximum seats in a Co-Op vs Trashy Raccoon 1v3 betrayal raid pod.
pub const MAX_RAID_SEATS: u8 = 4;

/// Hard upper bound on configurable truce cooldown duration (turns).
pub const MAX_TRUCE_COOLDOWN_TURNS: u8 = 12;

/// Errors emitted by bounty conservation, truce countdown, and betrayal guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BetrayalBoundsError {
    /// Recipient count must lie in `1..=MAX_RAID_SEATS`.
    #[error("invalid bounty recipient count {count}; expected 1..={MAX_RAID_SEATS}")]
    InvalidRecipientCount {
        /// Supplied recipient count.
        count: u8,
    },

    /// Seat index is outside `0..seat_count`.
    #[error("invalid raid seat index {seat}")]
    InvalidSeat {
        /// Out-of-range seat index.
        seat: u8,
    },

    /// A raider cannot betray themselves.
    #[error("self-betrayal forbidden for seat {seat}")]
    SelfBetrayalForbidden {
        /// Actor/target seat index.
        seat: u8,
    },

    /// Betrayal attempt rejected while a truce cooldown is still active.
    #[error("cannot betray while truce is active ({remaining_turns} turns remaining)")]
    TruceStillActive {
        /// Turns remaining before betrayal is allowed.
        remaining_turns: u8,
    },

    /// Truce protection lookup failed because the truce has expired.
    #[error("truce has expired")]
    TruceExpired,
}

/// Exact integer split of a conserved bounty pool across `1..=MAX_RAID_SEATS` recipients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BountyPoolSplit {
    /// Equal payout granted to each eligible recipient.
    pub per_recipient: u64,
    /// Indivisible remainder retained in the pool (strictly `< recipient_count`).
    pub remainder: u64,
    /// Number of recipients (`1..=MAX_RAID_SEATS`).
    pub recipient_count: u8,
    /// Original bounty pool total before splitting.
    pub pool_total: u64,
}

impl BountyPoolSplit {
    /// Recomputes `per_recipient * recipient_count + remainder` in `u128`.
    #[must_use]
    pub const fn accounted_total(self) -> u128 {
        (self.per_recipient as u128) * (self.recipient_count as u128) + (self.remainder as u128)
    }
}

/// Splits `pool_total` evenly across `recipient_count` with zero mint or loss.
pub const fn split_bounty_pool_exact_pure(
    pool_total: u64,
    recipient_count: u8,
) -> Result<BountyPoolSplit, BetrayalBoundsError> {
    if recipient_count == 0 || recipient_count > MAX_RAID_SEATS {
        return Err(BetrayalBoundsError::InvalidRecipientCount {
            count: recipient_count,
        });
    }
    let denom = recipient_count as u64;
    Ok(BountyPoolSplit {
        per_recipient: pool_total / denom,
        remainder: pool_total % denom,
        recipient_count,
        pool_total,
    })
}

/// Materializes individual recipient payouts and indivisible remainder.
///
/// Guarantees `payouts.iter().sum::<u64>() + remainder == pool_total`.
pub fn split_bounty_shares_vec(
    pool_total: u64,
    recipient_count: u8,
) -> Result<(Vec<u64>, u64), BetrayalBoundsError> {
    let split = split_bounty_pool_exact_pure(pool_total, recipient_count)?;
    Ok((
        vec![split.per_recipient; recipient_count as usize],
        split.remainder,
    ))
}

/// Clamps a truce cooldown duration into `0..=effective_max_turns`.
#[must_use]
pub const fn clamp_truce_turns_pure(raw_turns: u8, max_turns: u8) -> u8 {
    let eff_max = if max_turns > MAX_TRUCE_COOLDOWN_TURNS {
        MAX_TRUCE_COOLDOWN_TURNS
    } else {
        max_turns
    };
    if raw_turns > eff_max {
        eff_max
    } else {
        raw_turns
    }
}

/// Advances a truce cooldown monotonically downward (`next <= clamped_prev`).
#[must_use]
pub const fn tick_truce_cooldown_pure(remaining_turns: u8, elapsed_turns: u8, max_turns: u8) -> u8 {
    let current = clamp_truce_turns_pure(remaining_turns, max_turns);
    current.saturating_sub(elapsed_turns)
}

/// Fails closed unless a truce currently has at least 1 turn remaining.
pub const fn validate_truce_protection_pure(
    truce_remaining_turns: u8,
) -> Result<(), BetrayalBoundsError> {
    if truce_remaining_turns == 0 {
        return Err(BetrayalBoundsError::TruceExpired);
    }
    Ok(())
}

/// Validates a betrayal action fail-closed: valid seat bounds, no self-betrayal,
/// and no active truce cooldown remaining.
pub const fn validate_betrayal_target_pure(
    actor_seat: u8,
    target_seat: u8,
    seat_count: u8,
    truce_remaining_turns: u8,
) -> Result<(), BetrayalBoundsError> {
    if seat_count == 0 || seat_count > MAX_RAID_SEATS {
        return Err(BetrayalBoundsError::InvalidRecipientCount { count: seat_count });
    }
    if actor_seat >= seat_count {
        return Err(BetrayalBoundsError::InvalidSeat { seat: actor_seat });
    }
    if target_seat >= seat_count {
        return Err(BetrayalBoundsError::InvalidSeat { seat: target_seat });
    }
    if actor_seat == target_seat {
        return Err(BetrayalBoundsError::SelfBetrayalForbidden { seat: actor_seat });
    }
    if truce_remaining_turns > 0 {
        return Err(BetrayalBoundsError::TruceStillActive {
            remaining_turns: truce_remaining_turns,
        });
    }
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_bounty_pool_exact_conservation() {
        let pool_total = kani::any::<u64>();
        let recipient_count = kani::any::<u8>();
        let res = split_bounty_pool_exact_pure(pool_total, recipient_count);
        let valid = recipient_count >= 1 && recipient_count <= MAX_RAID_SEATS;
        assert_eq!(res.is_ok(), valid);
        if let Ok(split) = res {
            assert_eq!(split.accounted_total(), pool_total as u128);
            assert!(split.remainder < (recipient_count as u64));
        }
    }

    #[kani::proof]
    fn prove_truce_timer_monotonic_and_self_betrayal_blocked() {
        let rem = kani::any::<u8>();
        let elapsed = kani::any::<u8>();
        let max_turns = kani::any::<u8>();
        let actor = kani::any::<u8>();
        let target = kani::any::<u8>();
        let seat_count = kani::any::<u8>();

        let eff_max = if max_turns > MAX_TRUCE_COOLDOWN_TURNS {
            MAX_TRUCE_COOLDOWN_TURNS
        } else {
            max_turns
        };
        let clamped_prev = clamp_truce_turns_pure(rem, max_turns);
        let next = tick_truce_cooldown_pure(rem, elapsed, max_turns);
        assert!(next <= clamped_prev);
        assert!(next <= eff_max);

        if rem == 0 {
            assert_eq!(
                validate_truce_protection_pure(rem),
                Err(BetrayalBoundsError::TruceExpired)
            );
        } else {
            assert!(validate_truce_protection_pure(rem).is_ok());
        }

        if seat_count >= 1 && seat_count <= MAX_RAID_SEATS && actor < seat_count {
            if target == actor {
                assert_eq!(
                    validate_betrayal_target_pure(actor, target, seat_count, rem),
                    Err(BetrayalBoundsError::SelfBetrayalForbidden { seat: actor })
                );
            } else if target < seat_count && rem > 0 {
                assert_eq!(
                    validate_betrayal_target_pure(actor, target, seat_count, rem),
                    Err(BetrayalBoundsError::TruceStillActive {
                        remaining_turns: rem,
                    })
                );
            }
        }
    }
}
