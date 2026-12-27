//! Pure-integer quest progress clamping, exact milestone unlock checks, and
//! Mastery Pass double-claim prevention with free vs premium track isolation.
//!
//! Reuses [`MasteryLane`], [`MAX_MASTERY_LEVEL`], [`XP_PER_LEVEL`],
//! [`QuestCadence`], [`fnv1a_64`], and [`fnv1a_64_update`]. Zero Bevy, zero
//! floats, zero unordered maps, zero wall-clock calls, zero RNG, and
//! `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::mastery::{MAX_MASTERY_LEVEL, MasteryLane, MasteryTrackState, XP_PER_LEVEL};
use crate::quests::{ActiveQuest, QuestCadence};
use crate::{fnv1a_64, fnv1a_64_update};

/// Domain separator for deterministic claim receipt digests.
const CLAIM_RECEIPT_SEED: u64 = 0xcbf2_9ce4_8422_2325_u64;

/// Bitmask covering all valid Mastery Pass tiers `1..=MAX_MASTERY_LEVEL`.
///
/// `MAX_MASTERY_LEVEL` is `50`, so bits `0..50` fit in a single `u64`.
pub const MASTERY_VALID_TIER_MASK: u64 = (1_u64 << (MAX_MASTERY_LEVEL as u32)) - 1;

/// Number of unconditional Kani harnesses defined in this module.
pub const QUEST_MASTERY_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by quest clamping and Mastery Pass claim guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum QuestClaimBoundsError {
    /// Quest target must be strictly positive (`>= 1`).
    #[error("quest target must be greater than zero")]
    ZeroTarget,

    /// Quest has not reached its completion milestone.
    #[error("quest is incomplete ({progress}/{target})")]
    Incomplete {
        /// Current clamped progress.
        progress: u32,
        /// Required target milestone.
        target: u32,
    },

    /// Quest reward has already been claimed.
    #[error("quest reward has already been claimed")]
    AlreadyClaimed,

    /// Mastery tier index is outside `1..=MAX_MASTERY_LEVEL`.
    #[error("invalid mastery tier {tier}; expected 1..={max_tier}")]
    InvalidTier {
        /// Requested tier index.
        tier: u8,
        /// Maximum valid tier index.
        max_tier: u8,
    },

    /// Mastery tier has not been unlocked by cumulative XP.
    #[error("mastery tier {requested} is locked (unlocked tier {unlocked})")]
    TierLocked {
        /// Requested tier index.
        requested: u8,
        /// Highest currently unlocked tier.
        unlocked: u8,
    },

    /// Astral (premium) lane reward requires an unlocked Astral Pass.
    #[error("astral pass is required to claim mastery tier {tier}")]
    PremiumPassRequired {
        /// Requested tier index.
        tier: u8,
    },

    /// Mastery reward for `(tier, lane)` has already been claimed.
    #[error("mastery tier {tier} ({lane:?}) has already been claimed")]
    TierAlreadyClaimed {
        /// Already-claimed tier index.
        tier: u8,
        /// Track lane (`Free` or `Astral`).
        lane: MasteryLane,
    },
}

/// Compact pure-integer snapshot of a daily or weekly quest's claim state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestProgressRecord {
    /// Daily or weekly cadence.
    pub cadence: QuestCadence,
    /// Stable 64-bit FNV-1a digest of the quest identifier.
    pub quest_id_hash: u64,
    /// Period index (`day_index` for daily, `week_index` for weekly).
    pub period_index: u64,
    /// Clamped progress counter in `0..=target`.
    pub progress: u32,
    /// Completion milestone threshold (`>= 1`).
    pub target: u32,
    /// Whether the reward has already been claimed.
    pub claimed: bool,
}

impl QuestProgressRecord {
    /// Builds a fresh unclaimed quest record starting at zero progress.
    #[must_use]
    pub const fn new(
        cadence: QuestCadence,
        quest_id_hash: u64,
        period_index: u64,
        target: u32,
    ) -> Self {
        Self {
            cadence,
            quest_id_hash,
            period_index,
            progress: 0,
            target,
            claimed: false,
        }
    }

    /// Converts an [`ActiveQuest`] into a compact [`QuestProgressRecord`].
    #[must_use]
    pub fn from_active_quest(quest: &ActiveQuest) -> Self {
        Self {
            cadence: quest.cadence,
            quest_id_hash: fnv1a_64(quest.id.as_bytes()),
            period_index: quest.assigned_period,
            progress: quest.progress.min(quest.target),
            target: quest.target,
            claimed: quest.claimed,
        }
    }

    /// Advances progress strictly clamped to `0..=self.target`.
    ///
    /// Returns the effective delta applied (always `0` when already claimed,
    /// when `target == 0`, or when already at or above `target`).
    pub fn apply_progress(&mut self, delta: u32) -> u32 {
        if self.claimed {
            self.progress = self.progress.min(self.target);
            return 0;
        }
        let (next, applied) = clamp_quest_progress_pure(self.progress, delta, self.target);
        self.progress = next;
        applied
    }

    /// Returns `true` when `target > 0` and `progress >= target`.
    #[must_use]
    pub const fn is_milestone_unlocked(&self) -> bool {
        is_quest_milestone_unlocked_pure(self.progress, self.target)
    }

    /// Returns `true` when the quest reward can be claimed right now.
    #[must_use]
    pub const fn can_claim(&self) -> bool {
        quest_can_claim_pure(self.progress, self.target, self.claimed)
    }

    /// Claims this quest reward exactly once and returns its receipt digest.
    pub fn claim(&mut self) -> Result<u64, QuestClaimBoundsError> {
        let (updated, receipt) = try_claim_quest_pure(*self)?;
        *self = updated;
        Ok(receipt)
    }
}

/// Advances quest progress with overflow-safe clamping to `0..=target`.
///
/// Returns `(next_progress, applied_delta)`. Corrupted inputs with
/// `progress > target` are clamped down to `target` with `applied_delta == 0`.
#[must_use]
pub const fn clamp_quest_progress_pure(progress: u32, delta: u32, target: u32) -> (u32, u32) {
    if target == 0 {
        return (0, 0);
    }
    let current = if progress > target { target } else { progress };
    let summed = current.saturating_add(delta);
    let next = if summed > target { target } else { summed };
    let applied = next.saturating_sub(current);
    (next, applied)
}

/// Exact milestone check: a quest unlocks only when `target > 0` and `progress >= target`.
#[must_use]
pub const fn is_quest_milestone_unlocked_pure(progress: u32, target: u32) -> bool {
    target > 0 && progress >= target
}

/// Returns `true` iff the quest is unlocked and has not yet been claimed.
#[must_use]
pub const fn quest_can_claim_pure(progress: u32, target: u32, claimed: bool) -> bool {
    !claimed && is_quest_milestone_unlocked_pure(progress, target)
}

/// Pure single-claim state transition for a [`QuestProgressRecord`].
///
/// Returns `(updated_record, receipt_digest)` on success and rejects zero
/// targets, incomplete quests, and duplicate claims fail-closed.
pub fn try_claim_quest_pure(
    record: QuestProgressRecord,
) -> Result<(QuestProgressRecord, u64), QuestClaimBoundsError> {
    if record.target == 0 {
        return Err(QuestClaimBoundsError::ZeroTarget);
    }
    if record.claimed {
        return Err(QuestClaimBoundsError::AlreadyClaimed);
    }
    let clamped = record.progress.min(record.target);
    if !is_quest_milestone_unlocked_pure(clamped, record.target) {
        return Err(QuestClaimBoundsError::Incomplete {
            progress: clamped,
            target: record.target,
        });
    }
    let updated = QuestProgressRecord {
        progress: clamped,
        claimed: true,
        ..record
    };
    let receipt = quest_claim_receipt_digest(&updated);
    Ok((updated, receipt))
}

/// Computes a deterministic 64-bit FNV-1a receipt digest for a claimed quest.
#[must_use]
pub fn quest_claim_receipt_digest(record: &QuestProgressRecord) -> u64 {
    let cadence_tag = match record.cadence {
        QuestCadence::Daily => 1_u8,
        QuestCadence::Weekly => 2_u8,
    };
    let mut hash = CLAIM_RECEIPT_SEED;
    hash = fnv1a_64_update(hash, &[cadence_tag]);
    hash = fnv1a_64_update(hash, &record.quest_id_hash.to_le_bytes());
    hash = fnv1a_64_update(hash, &record.period_index.to_le_bytes());
    hash = fnv1a_64_update(hash, &record.target.to_le_bytes());
    fnv1a_64_update(hash, &[u8::from(record.claimed)])
}

/// Computes the bit position (`1 << (tier - 1)`) for a mastery tier `1..=MAX_MASTERY_LEVEL`.
pub const fn tier_bit_pure(tier: u8) -> Result<u64, QuestClaimBoundsError> {
    if tier == 0 || tier > MAX_MASTERY_LEVEL {
        return Err(QuestClaimBoundsError::InvalidTier {
            tier,
            max_tier: MAX_MASTERY_LEVEL,
        });
    }
    Ok(1_u64 << ((tier - 1) as u32))
}

/// Maps cumulative XP to a bounded Mastery Pass tier in `1..=MAX_MASTERY_LEVEL`.
#[must_use]
pub const fn unlocked_tier_for_xp_pure(xp_total: u64) -> u8 {
    let max_gain = (MAX_MASTERY_LEVEL - 1) as u64;
    let gained = xp_total / XP_PER_LEVEL;
    let capped = if gained > max_gain { max_gain } else { gained };
    1 + (capped as u8)
}

/// Pure single-claim check and bitmask update for one Mastery Pass `(tier, lane)`.
///
/// Guarantees:
/// - Rejects tiers outside `1..=MAX_MASTERY_LEVEL`.
/// - Rejects tiers above `unlocked_tier`.
/// - Rejects `MasteryLane::Astral` claims when `premium_unlocked == false`.
/// - Rejects duplicate claims when the target bit is already set.
/// - Mutates only the requested lane's mask, keeping Free and Astral isolated.
pub const fn try_claim_mastery_mask_pure(
    unlocked_tier: u8,
    premium_unlocked: bool,
    claimed_free_mask: u64,
    claimed_astral_mask: u64,
    tier: u8,
    lane: MasteryLane,
) -> Result<(u64, u64), QuestClaimBoundsError> {
    let bit = match tier_bit_pure(tier) {
        Ok(b) => b,
        Err(err) => return Err(err),
    };
    let capped_unlocked = if unlocked_tier == 0 {
        1
    } else if unlocked_tier > MAX_MASTERY_LEVEL {
        MAX_MASTERY_LEVEL
    } else {
        unlocked_tier
    };
    if tier > capped_unlocked {
        return Err(QuestClaimBoundsError::TierLocked {
            requested: tier,
            unlocked: capped_unlocked,
        });
    }
    match lane {
        MasteryLane::Free => {
            if (claimed_free_mask & bit) != 0 {
                return Err(QuestClaimBoundsError::TierAlreadyClaimed { tier, lane });
            }
            Ok((claimed_free_mask | bit, claimed_astral_mask))
        }
        MasteryLane::Astral => {
            if !premium_unlocked {
                return Err(QuestClaimBoundsError::PremiumPassRequired { tier });
            }
            if (claimed_astral_mask & bit) != 0 {
                return Err(QuestClaimBoundsError::TierAlreadyClaimed { tier, lane });
            }
            Ok((claimed_free_mask, claimed_astral_mask | bit))
        }
    }
}

/// Compact bitmask ledger tracking Mastery Pass claims across Free and Astral lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasteryClaimLedger {
    /// Cumulative XP earned on the Mastery Pass track.
    pub xp_total: u64,
    /// Whether the premium (`Astral`) reward lane is unlocked.
    pub premium_unlocked: bool,
    /// Bitmask of claimed `Free` lane tiers (`bit i` = tier `i + 1`).
    pub claimed_free_mask: u64,
    /// Bitmask of claimed `Astral` lane tiers (`bit i` = tier `i + 1`).
    pub claimed_astral_mask: u64,
}

impl Default for MasteryClaimLedger {
    fn default() -> Self {
        Self::new(false)
    }
}

impl MasteryClaimLedger {
    /// Initializes an empty ledger at tier 1 with zero XP.
    #[must_use]
    pub const fn new(premium_unlocked: bool) -> Self {
        Self {
            xp_total: 0,
            premium_unlocked,
            claimed_free_mask: 0,
            claimed_astral_mask: 0,
        }
    }

    /// Snapshots an existing [`MasteryTrackState`] into a compact claim ledger.
    ///
    /// Tiers outside `1..=MAX_MASTERY_LEVEL` are ignored rather than panicking.
    #[must_use]
    pub fn from_mastery_track_state(state: &MasteryTrackState) -> Self {
        let clamped_level = state.level.clamp(1, MAX_MASTERY_LEVEL);
        let derived_xp = u64::from(clamped_level - 1)
            .saturating_mul(XP_PER_LEVEL)
            .saturating_add(state.xp_into_level);
        let mut claimed_free_mask = 0_u64;
        for &tier in &state.claimed_free_levels {
            if let Ok(bit) = tier_bit_pure(tier) {
                claimed_free_mask |= bit;
            }
        }
        let mut claimed_astral_mask = 0_u64;
        for &tier in &state.claimed_astral_levels {
            if let Ok(bit) = tier_bit_pure(tier) {
                claimed_astral_mask |= bit;
            }
        }
        Self {
            xp_total: derived_xp,
            premium_unlocked: state.astral_pass_unlocked,
            claimed_free_mask,
            claimed_astral_mask,
        }
    }

    /// Returns the highest unlocked tier (`1..=MAX_MASTERY_LEVEL`).
    #[must_use]
    pub const fn unlocked_tier(&self) -> u8 {
        unlocked_tier_for_xp_pure(self.xp_total)
    }

    /// Adds XP using saturating arithmetic and returns the newly unlocked tier.
    pub const fn add_xp(&mut self, delta: u64) -> u8 {
        self.xp_total = self.xp_total.saturating_add(delta);
        self.unlocked_tier()
    }

    /// Unlocks the premium (`Astral`) lane.
    pub const fn unlock_premium(&mut self) {
        self.premium_unlocked = true;
    }

    /// Returns `true` if `(tier, lane)` is valid and already claimed.
    #[must_use]
    pub const fn is_claimed(&self, tier: u8, lane: MasteryLane) -> bool {
        let Ok(bit) = tier_bit_pure(tier) else {
            return false;
        };
        let mask = match lane {
            MasteryLane::Free => self.claimed_free_mask,
            MasteryLane::Astral => self.claimed_astral_mask,
        };
        (mask & bit) != 0
    }

    /// Claims `(tier, lane)` at most once and returns a deterministic receipt digest.
    pub fn claim_tier(
        &mut self,
        tier: u8,
        lane: MasteryLane,
    ) -> Result<u64, QuestClaimBoundsError> {
        let (next_free, next_astral) = try_claim_mastery_mask_pure(
            self.unlocked_tier(),
            self.premium_unlocked,
            self.claimed_free_mask,
            self.claimed_astral_mask,
            tier,
            lane,
        )?;
        self.claimed_free_mask = next_free;
        self.claimed_astral_mask = next_astral;
        Ok(self.tier_receipt_digest(tier, lane))
    }

    /// Counts claimed tiers in `lane` (ignoring out-of-range bits).
    #[must_use]
    pub const fn claimed_count(&self, lane: MasteryLane) -> u32 {
        let mask = match lane {
            MasteryLane::Free => self.claimed_free_mask,
            MasteryLane::Astral => self.claimed_astral_mask,
        };
        (mask & MASTERY_VALID_TIER_MASK).count_ones()
    }

    /// Returns `true` when all claimed bits are valid tiers within `1..=unlocked_tier`
    /// and no Astral tier is claimed without the premium pass.
    #[must_use]
    pub const fn invariants_hold(&self) -> bool {
        if (self.claimed_free_mask & !MASTERY_VALID_TIER_MASK) != 0 {
            return false;
        }
        if (self.claimed_astral_mask & !MASTERY_VALID_TIER_MASK) != 0 {
            return false;
        }
        let unlocked = self.unlocked_tier();
        let unlocked_mask = (1_u64 << (unlocked as u32)) - 1;
        if (self.claimed_free_mask & !unlocked_mask) != 0 {
            return false;
        }
        if (self.claimed_astral_mask & !unlocked_mask) != 0 {
            return false;
        }
        if !self.premium_unlocked && self.claimed_astral_mask != 0 {
            return false;
        }
        true
    }

    /// Computes a deterministic 64-bit FNV-1a receipt digest for `(tier, lane)`.
    #[must_use]
    pub fn tier_receipt_digest(&self, tier: u8, lane: MasteryLane) -> u64 {
        let lane_tag = match lane {
            MasteryLane::Free => 1_u8,
            MasteryLane::Astral => 2_u8,
        };
        let mut hash = CLAIM_RECEIPT_SEED;
        hash = fnv1a_64_update(hash, &[lane_tag, tier]);
        hash = fnv1a_64_update(hash, &self.claimed_free_mask.to_le_bytes());
        fnv1a_64_update(hash, &self.claimed_astral_mask.to_le_bytes())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_quest_progress_clamp_and_single_claim() {
        let progress = kani::any::<u32>();
        let delta = kani::any::<u32>();
        let target = kani::any::<u32>();
        let claimed = kani::any::<bool>();
        let is_weekly = kani::any::<bool>();

        let (next, applied) = clamp_quest_progress_pure(progress, delta, target);
        if target == 0 {
            assert_eq!(next, 0);
            assert_eq!(applied, 0);
            assert!(!is_quest_milestone_unlocked_pure(next, target));
        } else {
            assert!(next <= target);
            let baseline = if progress > target { target } else { progress };
            assert!(next >= baseline);
            assert_eq!(applied, next - baseline);
            assert_eq!(
                is_quest_milestone_unlocked_pure(next, target),
                next == target
            );
        }

        let cadence = if is_weekly {
            QuestCadence::Weekly
        } else {
            QuestCadence::Daily
        };
        let record = QuestProgressRecord {
            cadence,
            quest_id_hash: 0x0123_4567_89ab_cdef,
            period_index: 7,
            progress,
            target,
            claimed,
        };
        let expected_ok = quest_can_claim_pure(progress, target, claimed);
        let first = try_claim_quest_pure(record);
        assert_eq!(first.is_ok(), expected_ok);
        if let Ok((after, _receipt)) = first {
            assert!(after.claimed);
            assert!(after.progress <= after.target);
            let second = try_claim_quest_pure(after);
            assert_eq!(second, Err(QuestClaimBoundsError::AlreadyClaimed));
        }
    }

    #[kani::proof]
    fn prove_mastery_double_claim_rejected_and_tracks_isolated() {
        let xp_total = kani::any::<u64>();
        let premium_unlocked = kani::any::<bool>();
        let free_mask = kani::any::<u64>();
        let astral_mask = kani::any::<u64>();
        let tier = kani::any::<u8>();
        let is_astral = kani::any::<bool>();

        let unlocked = unlocked_tier_for_xp_pure(xp_total);
        assert!((1..=MAX_MASTERY_LEVEL).contains(&unlocked));

        let lane = if is_astral {
            MasteryLane::Astral
        } else {
            MasteryLane::Free
        };
        let first = try_claim_mastery_mask_pure(
            unlocked,
            premium_unlocked,
            free_mask,
            astral_mask,
            tier,
            lane,
        );

        if tier == 0 || tier > MAX_MASTERY_LEVEL {
            assert_eq!(
                first,
                Err(QuestClaimBoundsError::InvalidTier {
                    tier,
                    max_tier: MAX_MASTERY_LEVEL,
                })
            );
            return;
        }
        if tier > unlocked {
            assert_eq!(
                first,
                Err(QuestClaimBoundsError::TierLocked {
                    requested: tier,
                    unlocked,
                })
            );
            return;
        }
        if is_astral && !premium_unlocked {
            assert_eq!(
                first,
                Err(QuestClaimBoundsError::PremiumPassRequired { tier })
            );
            return;
        }

        if let Ok((next_free, next_astral)) = first {
            let bit = 1_u64 << ((tier - 1) as u32);
            match lane {
                MasteryLane::Free => {
                    assert_eq!(free_mask & bit, 0);
                    assert_eq!(next_free, free_mask | bit);
                    assert_eq!(next_astral, astral_mask);
                }
                MasteryLane::Astral => {
                    assert_eq!(astral_mask & bit, 0);
                    assert_eq!(next_free, free_mask);
                    assert_eq!(next_astral, astral_mask | bit);
                }
            }
            let second = try_claim_mastery_mask_pure(
                unlocked,
                premium_unlocked,
                next_free,
                next_astral,
                tier,
                lane,
            );
            assert_eq!(
                second,
                Err(QuestClaimBoundsError::TierAlreadyClaimed { tier, lane })
            );
        }
    }
}
