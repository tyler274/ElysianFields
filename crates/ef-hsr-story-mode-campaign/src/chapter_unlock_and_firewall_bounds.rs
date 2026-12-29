//! Monotonic chapter unlock ordering, book-indexed spoiler firewall gating
//! (`min_book <= current_book`), and idempotent bounded chapter reward claims.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::catalog::CAMPAIGN_CHAPTER_COUNT;
use crate::save_state::CAMPAIGN_CLEAR_VALID_MASK;

/// Highest valid story book ordinal covered by the campaign firewall (`1..=7`).
pub const MAX_BOOK_INDEX: u8 = 7;

/// Minimum book ordinal required before the gated late-arc alias may appear.
pub const LATE_ARC_ALIAS_MIN_BOOK: u8 = 6;

/// Maximum credit reward granted by a single planetary chapter clear.
pub const MAX_CHAPTER_REWARD_CREDITS: u32 = 10_000;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const STORY_CAMPAIGN_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by chapter unlock, spoiler firewall, and reward claim guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterBoundsError {
    #[error("invalid chapter index {chapter_idx} (expected 0..{count})")]
    InvalidChapterIndex { chapter_idx: u8, count: usize },
    #[error("invalid campaign bitset 0x{bitset:08x} (reserved bits outside valid mask)")]
    InvalidBitset { bitset: u32 },
    #[error("chapter {chapter_idx} is locked until prerequisite chapter is cleared")]
    ChapterLocked { chapter_idx: u8 },
    #[error("chapter {chapter_idx} has not been cleared yet")]
    ChapterNotCleared { chapter_idx: u8 },
    #[error("reward for chapter {chapter_idx} was already claimed")]
    RewardAlreadyClaimed { chapter_idx: u8 },
    #[error("chapter reward {reward} exceeds cap {max}")]
    RewardExceedsCap { reward: u32, max: u32 },
    #[error("credit balance overflow while claiming chapter reward")]
    CreditOverflow,
}

/// Returns `true` when `chapter_idx` is unlocked under strict monotonic ordering.
#[must_use]
pub const fn chapter_is_unlocked_pure(clear_bitset: u32, chapter_idx: u8) -> bool {
    if (clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK) != 0 {
        return false;
    }
    if (chapter_idx as usize) >= CAMPAIGN_CHAPTER_COUNT {
        return false;
    }
    if chapter_idx == 0 {
        return true;
    }
    let prereq_bit = 1_u32 << (chapter_idx - 1);
    (clear_bitset & prereq_bit) != 0
}

/// Marks `chapter_idx` cleared when unlocked, returning a monotonically growing bitset.
pub const fn try_mark_chapter_cleared_pure(
    clear_bitset: u32,
    chapter_idx: u8,
) -> Result<u32, ChapterBoundsError> {
    if (clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK) != 0 {
        return Err(ChapterBoundsError::InvalidBitset {
            bitset: clear_bitset,
        });
    }
    if (chapter_idx as usize) >= CAMPAIGN_CHAPTER_COUNT {
        return Err(ChapterBoundsError::InvalidChapterIndex {
            chapter_idx,
            count: CAMPAIGN_CHAPTER_COUNT,
        });
    }
    if !chapter_is_unlocked_pure(clear_bitset, chapter_idx) {
        return Err(ChapterBoundsError::ChapterLocked { chapter_idx });
    }
    Ok(clear_bitset | (1_u32 << chapter_idx))
}

/// Returns `true` strictly when `min_book <= current_book` within `1..=MAX_BOOK_INDEX`.
#[must_use]
pub const fn is_content_visible_for_book_pure(min_book: u8, current_book: u8) -> bool {
    current_book <= MAX_BOOK_INDEX && min_book <= current_book
}

/// Returns `true` strictly when the gated late-arc alias is permitted at `current_book`.
#[must_use]
pub const fn is_late_arc_alias_allowed_pure(current_book: u8) -> bool {
    current_book >= LATE_ARC_ALIAS_MIN_BOOK && current_book <= MAX_BOOK_INDEX
}

/// Claims a single chapter clear reward idempotently with overflow-safe credit accounting.
pub const fn try_claim_chapter_reward_pure(
    clear_bitset: u32,
    claimed_bitset: u32,
    chapter_idx: u8,
    reward_credits: u32,
    current_credits: u64,
) -> Result<(u32, u64), ChapterBoundsError> {
    if (clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK) != 0 {
        return Err(ChapterBoundsError::InvalidBitset {
            bitset: clear_bitset,
        });
    }
    if (claimed_bitset & !CAMPAIGN_CLEAR_VALID_MASK) != 0 {
        return Err(ChapterBoundsError::InvalidBitset {
            bitset: claimed_bitset,
        });
    }
    if (chapter_idx as usize) >= CAMPAIGN_CHAPTER_COUNT {
        return Err(ChapterBoundsError::InvalidChapterIndex {
            chapter_idx,
            count: CAMPAIGN_CHAPTER_COUNT,
        });
    }
    if reward_credits > MAX_CHAPTER_REWARD_CREDITS {
        return Err(ChapterBoundsError::RewardExceedsCap {
            reward: reward_credits,
            max: MAX_CHAPTER_REWARD_CREDITS,
        });
    }
    let bit = 1_u32 << chapter_idx;
    if (clear_bitset & bit) == 0 {
        return Err(ChapterBoundsError::ChapterNotCleared { chapter_idx });
    }
    if (claimed_bitset & bit) != 0 {
        return Err(ChapterBoundsError::RewardAlreadyClaimed { chapter_idx });
    }
    match current_credits.checked_add(reward_credits as u64) {
        Some(next_credits) => Ok((claimed_bitset | bit, next_credits)),
        None => Err(ChapterBoundsError::CreditOverflow),
    }
}

/// Firewall-gated campaign lore or dialogue descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterFirewallEntry {
    pub entry_id: String,
    pub min_book: u8,
    pub requires_late_arc_alias: bool,
    pub summary: String,
}

/// Filters `entries` to strictly those safe to present at `current_book`.
#[must_use]
pub fn filter_visible_entries_for_book(
    entries: &[ChapterFirewallEntry],
    current_book: u8,
) -> Vec<&ChapterFirewallEntry> {
    entries
        .iter()
        .filter(|entry| {
            let book_ok = is_content_visible_for_book_pure(entry.min_book, current_book);
            let alias_ok =
                !entry.requires_late_arc_alias || is_late_arc_alias_allowed_pure(current_book);
            book_ok && alias_ok
        })
        .collect()
}

/// Stateful monotonic chapter unlock and idempotent reward claim ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChapterRewardClaimState {
    pub clear_bitset: u32,
    pub claimed_bitset: u32,
    pub total_credits: u64,
}

impl ChapterRewardClaimState {
    /// Creates an empty campaign progression and reward ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            clear_bitset: 0,
            claimed_bitset: 0,
            total_credits: 0,
        }
    }

    /// Marks `chapter_idx` cleared when unlocked.
    pub fn mark_cleared(&mut self, chapter_idx: u8) -> Result<(), ChapterBoundsError> {
        let next = try_mark_chapter_cleared_pure(self.clear_bitset, chapter_idx)?;
        self.clear_bitset = next;
        Ok(())
    }

    /// Claims `reward_credits` for `chapter_idx` exactly once.
    pub fn claim_reward(
        &mut self,
        chapter_idx: u8,
        reward_credits: u32,
    ) -> Result<u64, ChapterBoundsError> {
        let (next_claimed, next_credits) = try_claim_chapter_reward_pure(
            self.clear_bitset,
            self.claimed_bitset,
            chapter_idx,
            reward_credits,
            self.total_credits,
        )?;
        self.claimed_bitset = next_claimed;
        self.total_credits = next_credits;
        Ok(next_credits)
    }

    /// Verifies that every claimed chapter is cleared and no reserved bits are set.
    #[must_use]
    pub const fn invariants_hold(&self) -> bool {
        (self.clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK) == 0
            && (self.claimed_bitset & !CAMPAIGN_CLEAR_VALID_MASK) == 0
            && (self.claimed_bitset & !self.clear_bitset) == 0
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that future-book content and the gated late-arc alias
    /// are strictly blocked before their minimum book ordinal and above `MAX_BOOK_INDEX`.
    #[kani::proof]
    fn proof_spoiler_firewall_blocks_future_and_pre_5a() {
        let min_book: u8 = kani::any();
        let current_book: u8 = kani::any();
        let visible = is_content_visible_for_book_pure(min_book, current_book);
        if min_book > current_book || current_book > MAX_BOOK_INDEX {
            assert!(!visible);
        } else {
            assert!(visible);
        }

        let alias_ok = is_late_arc_alias_allowed_pure(current_book);
        if current_book < LATE_ARC_ALIAS_MIN_BOOK || current_book > MAX_BOOK_INDEX {
            assert!(!alias_ok);
        } else {
            assert!(alias_ok);
        }
    }

    /// Proves unconditionally that chapter clears grow monotonically without losing
    /// prior clears and that duplicate reward claims are rejected fail-closed.
    #[kani::proof]
    fn proof_chapter_unlock_and_reward_claim_idempotent() {
        let clear_bitset: u32 = kani::any();
        let chapter_idx: u8 = kani::any();
        if let Ok(next_clear) = try_mark_chapter_cleared_pure(clear_bitset, chapter_idx) {
            assert!((next_clear & clear_bitset) == clear_bitset);
            assert!((next_clear & !CAMPAIGN_CLEAR_VALID_MASK) == 0);
        }

        let claimed_bitset: u32 = kani::any();
        let reward: u32 = kani::any();
        let credits: u64 = kani::any();
        let claim = try_claim_chapter_reward_pure(
            clear_bitset,
            claimed_bitset,
            chapter_idx,
            reward,
            credits,
        );
        if (chapter_idx as usize) < CAMPAIGN_CHAPTER_COUNT
            && (clear_bitset & !CAMPAIGN_CLEAR_VALID_MASK) == 0
            && (claimed_bitset & !CAMPAIGN_CLEAR_VALID_MASK) == 0
            && (claimed_bitset & (1_u32 << chapter_idx)) != 0
            && reward <= MAX_CHAPTER_REWARD_CREDITS
            && (clear_bitset & (1_u32 << chapter_idx)) != 0
        {
            assert!(matches!(
                claim,
                Err(ChapterBoundsError::RewardAlreadyClaimed { .. })
            ));
        }
    }
}
