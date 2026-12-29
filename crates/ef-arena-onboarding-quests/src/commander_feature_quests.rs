//! Commander feature onboarding quests covering smart auto-pass & stack-interrupt hold,
//! Lapidary gem cutting & Intaglio/Reverse-Intaglio discovery, Ante starter-deck safety
//! & raid-satchel extraction, and Rule-0 decklist privacy toggling.
//!
//! Pure integer math, non-pay-to-win permanent learned gem-design ledger, FNV-1a 64-bit
//! digest backed by `ef-core`, zero network I/O, `wasm32`-clean.

use std::collections::BTreeSet;

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use serde::{Deserialize, Serialize};

use crate::types::FRAME_NARRATOR_ID;

/// Number of canonical Commander feature onboarding quests.
pub const FEATURE_QUEST_COUNT: usize = 4;

/// Bitmask covering all four Commander feature quests (`0b1111`).
pub const ALL_FEATURE_QUESTS_MASK: u8 = 0b1111;

/// Canonical identifiers for the four Commander feature onboarding quests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureQuestId {
    SmartAutoPassAndStackHold,
    LapidaryGemAndIntaglio,
    AnteStarterSafetyAndRaid,
    Rule0DecklistPrivacy,
}

impl FeatureQuestId {
    /// All four quests in canonical onboarding order.
    pub const ALL: [Self; FEATURE_QUEST_COUNT] = [
        Self::SmartAutoPassAndStackHold,
        Self::LapidaryGemAndIntaglio,
        Self::AnteStarterSafetyAndRaid,
        Self::Rule0DecklistPrivacy,
    ];

    /// Zero-based bit index in `0..4`.
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::SmartAutoPassAndStackHold => 0,
            Self::LapidaryGemAndIntaglio => 1,
            Self::AnteStarterSafetyAndRaid => 2,
            Self::Rule0DecklistPrivacy => 3,
        }
    }

    /// Single-bit mask for this quest.
    #[must_use]
    pub const fn bit(self) -> u8 {
        1u8 << self.index()
    }

    /// Total-function mapping from arbitrary `u8` to a valid [`FeatureQuestId`].
    #[must_use]
    pub const fn from_index(raw: u8) -> Self {
        match raw % (FEATURE_QUEST_COUNT as u8) {
            0 => Self::SmartAutoPassAndStackHold,
            1 => Self::LapidaryGemAndIntaglio,
            2 => Self::AnteStarterSafetyAndRaid,
            _ => Self::Rule0DecklistPrivacy,
        }
    }

    /// Returns the immutable non-pay-to-win specification for this quest.
    #[must_use]
    pub const fn spec(self) -> FeatureQuestSpec {
        match self {
            Self::SmartAutoPassAndStackHold => FeatureQuestSpec {
                id: self,
                slug: "commander.auto_pass_stack_hold",
                title: "Hold Priority on the Stack",
                objective: "Use smart auto-pass and interrupt a rival spell with hold-priority.",
                mastery_xp_reward: 150,
                raw_gem_shards_reward: 2,
                permanent_gem_design_id: "design.clockwork_compass_signet",
                preserves_starter_decks: true,
                pay_to_win_stat_bonus: 0,
                commercial_narrator_voice_id: FRAME_NARRATOR_ID,
            },
            Self::LapidaryGemAndIntaglio => FeatureQuestSpec {
                id: self,
                slug: "commander.lapidary_intaglio_discovery",
                title: "Cut, Carve, Keep Forever",
                objective: "Cut a gem and inspect both Front-Table and Reverse-Pavilion Intaglio tiers.",
                mastery_xp_reward: 200,
                raw_gem_shards_reward: 3,
                permanent_gem_design_id: "design.reverse_intaglio_rosette",
                preserves_starter_decks: true,
                pay_to_win_stat_bonus: 0,
                commercial_narrator_voice_id: FRAME_NARRATOR_ID,
            },
            Self::AnteStarterSafetyAndRaid => FeatureQuestSpec {
                id: self,
                slug: "commander.ante_safety_raid_satchel",
                title: "Protected Starters and Safe Extraction",
                objective: "Verify starter decks cannot enter Ante escrow and inspect the raid satchel.",
                mastery_xp_reward: 200,
                raw_gem_shards_reward: 3,
                permanent_gem_design_id: "design.aegis_vault_bezel",
                preserves_starter_decks: true,
                pay_to_win_stat_bonus: 0,
                commercial_narrator_voice_id: FRAME_NARRATOR_ID,
            },
            Self::Rule0DecklistPrivacy => FeatureQuestSpec {
                id: self,
                slug: "commander.rule0_decklist_privacy",
                title: "Table Privacy and Rule-0 Agreements",
                objective: "Toggle decklist visibility between Closed and Open in a Commander pod lobby.",
                mastery_xp_reward: 150,
                raw_gem_shards_reward: 2,
                permanent_gem_design_id: "design.veil_shutter_lattice",
                preserves_starter_decks: true,
                pay_to_win_stat_bonus: 0,
                commercial_narrator_voice_id: FRAME_NARRATOR_ID,
            },
        }
    }
}

/// Static immutable specification for a Commander feature onboarding quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureQuestSpec {
    pub id: FeatureQuestId,
    pub slug: &'static str,
    pub title: &'static str,
    pub objective: &'static str,
    pub mastery_xp_reward: u32,
    pub raw_gem_shards_reward: u32,
    pub permanent_gem_design_id: &'static str,
    pub preserves_starter_decks: bool,
    pub pay_to_win_stat_bonus: u32,
    pub commercial_narrator_voice_id: &'static str,
}

/// Returns all four canonical Commander feature onboarding quest specs.
#[must_use]
pub const fn default_feature_quest_specs() -> [FeatureQuestSpec; FEATURE_QUEST_COUNT] {
    [
        FeatureQuestId::SmartAutoPassAndStackHold.spec(),
        FeatureQuestId::LapidaryGemAndIntaglio.spec(),
        FeatureQuestId::AnteStarterSafetyAndRaid.spec(),
        FeatureQuestId::Rule0DecklistPrivacy.spec(),
    ]
}

/// Outcome of attempting to claim a quest reward against [`FeatureQuestLedgerMask`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureClaimResult {
    Claimed,
    AlreadyClaimed,
    NotCompleted,
}

/// Detailed outcome returned by [`CommanderFeatureQuestLedger::claim_quest_reward`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FeatureClaimOutcome {
    Claimed {
        quest_id: FeatureQuestId,
        permanent_gem_design_id: String,
        mastery_xp: u32,
        raw_gem_shards: u32,
    },
    AlreadyClaimed {
        quest_id: FeatureQuestId,
    },
    NotCompleted {
        quest_id: FeatureQuestId,
    },
}

/// Allocation-free pure-integer bitmask state model for quest completion and idempotent claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FeatureQuestLedgerMask {
    pub completed_mask: u8,
    pub claimed_mask: u8,
    pub total_xp_awarded: u32,
    pub total_raw_shards_awarded: u32,
    pub permanent_design_count: u8,
}

impl FeatureQuestLedgerMask {
    /// Constructs a canonical valid mask state from raw bits (`claimed` is masked to `completed`).
    #[must_use]
    pub const fn from_raw(raw_completed: u8, raw_claimed: u8) -> Self {
        let completed_mask = raw_completed & ALL_FEATURE_QUESTS_MASK;
        let claimed_mask = (raw_claimed & ALL_FEATURE_QUESTS_MASK) & completed_mask;
        let mut total_xp = 0u32;
        let mut total_shards = 0u32;
        let mut design_count = 0u8;
        let mut idx = 0u8;
        while idx < FEATURE_QUEST_COUNT as u8 {
            let q = FeatureQuestId::from_index(idx);
            if (claimed_mask & q.bit()) != 0 {
                let spec = q.spec();
                total_xp = total_xp.saturating_add(spec.mastery_xp_reward);
                total_shards = total_shards.saturating_add(spec.raw_gem_shards_reward);
                design_count = design_count.saturating_add(1);
            }
            idx += 1;
        }
        Self {
            completed_mask,
            claimed_mask,
            total_xp_awarded: total_xp,
            total_raw_shards_awarded: total_shards,
            permanent_design_count: design_count,
        }
    }

    /// Number of completed quests (`0..=4`).
    #[must_use]
    pub const fn completed_count(self) -> u8 {
        self.completed_mask.count_ones() as u8
    }

    /// Number of claimed quests (`0..=4`).
    #[must_use]
    pub const fn claimed_count(self) -> u8 {
        self.claimed_mask.count_ones() as u8
    }

    /// Monotonically marks `quest` completed without ever clearing prior bits.
    #[must_use]
    pub const fn complete_quest(self, quest: FeatureQuestId) -> Self {
        Self {
            completed_mask: (self.completed_mask | quest.bit()) & ALL_FEATURE_QUESTS_MASK,
            ..self
        }
    }

    /// Idempotently claims the reward for `quest` if completed and not yet claimed.
    #[must_use]
    pub const fn claim_reward(self, quest: FeatureQuestId) -> (Self, FeatureClaimResult) {
        let bit = quest.bit();
        if (self.completed_mask & bit) == 0 {
            return (self, FeatureClaimResult::NotCompleted);
        }
        if (self.claimed_mask & bit) != 0 {
            return (self, FeatureClaimResult::AlreadyClaimed);
        }
        let spec = quest.spec();
        let next = Self {
            completed_mask: self.completed_mask,
            claimed_mask: self.claimed_mask | bit,
            total_xp_awarded: self.total_xp_awarded.saturating_add(spec.mastery_xp_reward),
            total_raw_shards_awarded: self
                .total_raw_shards_awarded
                .saturating_add(spec.raw_gem_shards_reward),
            permanent_design_count: self.permanent_design_count.saturating_add(1),
        };
        (next, FeatureClaimResult::Claimed)
    }
}

/// Persistent non-pay-to-win Commander feature quest ledger with permanent learned gem designs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderFeatureQuestLedger {
    pub player_id: String,
    pub mask_state: FeatureQuestLedgerMask,
    /// Strictly append-only learned gem/intaglio designs (no removal API exists).
    pub permanent_learned_designs: BTreeSet<String>,
    pub starter_decks_intact: bool,
    pub pay_to_win_bonus_total: u32,
}

impl CommanderFeatureQuestLedger {
    /// Creates an empty quest ledger for `player_id`.
    #[must_use]
    pub fn new(player_id: impl Into<String>) -> Self {
        Self {
            player_id: player_id.into(),
            mask_state: FeatureQuestLedgerMask::default(),
            permanent_learned_designs: BTreeSet::new(),
            starter_decks_intact: true,
            pay_to_win_bonus_total: 0,
        }
    }

    /// Marks `quest` completed. Returns `true` if newly completed.
    pub fn record_completion(&mut self, quest: FeatureQuestId) -> bool {
        let before = self.mask_state.completed_mask;
        self.mask_state = self.mask_state.complete_quest(quest);
        self.mask_state.completed_mask != before
    }

    /// Claims `quest`'s non-pay-to-win reward idempotently.
    pub fn claim_quest_reward(&mut self, quest: FeatureQuestId) -> FeatureClaimOutcome {
        let (next, result) = self.mask_state.claim_reward(quest);
        self.mask_state = next;
        match result {
            FeatureClaimResult::Claimed => {
                let spec = quest.spec();
                let _ = self
                    .permanent_learned_designs
                    .insert(spec.permanent_gem_design_id.to_owned());
                FeatureClaimOutcome::Claimed {
                    quest_id: quest,
                    permanent_gem_design_id: spec.permanent_gem_design_id.to_owned(),
                    mastery_xp: spec.mastery_xp_reward,
                    raw_gem_shards: spec.raw_gem_shards_reward,
                }
            }
            FeatureClaimResult::AlreadyClaimed => {
                FeatureClaimOutcome::AlreadyClaimed { quest_id: quest }
            }
            FeatureClaimResult::NotCompleted => {
                FeatureClaimOutcome::NotCompleted { quest_id: quest }
            }
        }
    }

    /// Returns `true` when zero competitive stat bonuses exist (strictly non-pay-to-win).
    #[must_use]
    pub const fn is_non_pay_to_win(&self) -> bool {
        self.pay_to_win_bonus_total == 0
    }

    /// Returns the number of permanently retained learned gem designs (unchanged on raid loss).
    #[must_use]
    pub fn permanent_design_count(&self) -> usize {
        self.permanent_learned_designs.len()
    }

    /// Computes a deterministic 64-bit FNV-1a digest using `ef-core`.
    #[must_use]
    pub fn digest_fnv1a(&self) -> u64 {
        let mut h = FNV1A_OFFSET_BASIS_64;
        h = fnv1a_64_update(h, &(self.player_id.len() as u64).to_le_bytes());
        h = fnv1a_64_update(h, self.player_id.as_bytes());
        h = fnv1a_64_update(h, &[self.mask_state.completed_mask]);
        h = fnv1a_64_update(h, &[self.mask_state.claimed_mask]);
        h = fnv1a_64_update(h, &self.mask_state.total_xp_awarded.to_le_bytes());
        h = fnv1a_64_update(h, &self.mask_state.total_raw_shards_awarded.to_le_bytes());
        h = fnv1a_64_update(h, &[self.mask_state.permanent_design_count]);
        h = fnv1a_64_update(h, &[u8::from(self.starter_decks_intact)]);
        h = fnv1a_64_update(h, &self.pay_to_win_bonus_total.to_le_bytes());
        h = fnv1a_64_update(
            h,
            &(self.permanent_learned_designs.len() as u64).to_le_bytes(),
        );
        for design in &self.permanent_learned_designs {
            h = fnv1a_64_update(h, &(design.len() as u64).to_le_bytes());
            h = fnv1a_64_update(h, design.as_bytes());
        }
        h
    }

    /// Returns the lowercase 16-hex-character FNV-1a digest of this ledger.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        format!("{:016x}", self.digest_fnv1a())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that recording quest completion is monotonically non-decreasing
    /// and never clears any previously completed quest bit.
    #[kani::proof]
    fn verify_quest_completion_counter_monotonic() {
        let raw_completed: u8 = kani::any();
        let raw_claimed: u8 = kani::any();
        let quest_idx: u8 = kani::any();

        let state = FeatureQuestLedgerMask::from_raw(raw_completed, raw_claimed);
        let quest = FeatureQuestId::from_index(quest_idx);
        let next = state.complete_quest(quest);

        assert!(next.completed_count() >= state.completed_count());
        assert!((state.completed_mask & next.completed_mask) == state.completed_mask);
        assert!(next.claimed_mask == state.claimed_mask);
        assert!(next.completed_count() <= FEATURE_QUEST_COUNT as u8);
    }

    /// Proves unconditionally that claiming a quest reward is strictly idempotent and
    /// never double-awards mastery XP, raw gem shards, or permanent gem designs.
    #[kani::proof]
    fn verify_claim_reward_idempotent_no_double_award() {
        let raw_completed: u8 = kani::any();
        let raw_claimed: u8 = kani::any();
        let quest_idx: u8 = kani::any();

        let state = FeatureQuestLedgerMask::from_raw(raw_completed, raw_claimed);
        let quest = FeatureQuestId::from_index(quest_idx);

        let (after_first, first_res) = state.claim_reward(quest);
        let (after_second, second_res) = after_first.claim_reward(quest);

        assert!(after_second == after_first);
        assert!(after_second.total_xp_awarded == after_first.total_xp_awarded);
        assert!(after_second.total_raw_shards_awarded == after_first.total_raw_shards_awarded);
        assert!(after_second.permanent_design_count == after_first.permanent_design_count);
        assert!(second_res != FeatureClaimResult::Claimed);

        if (state.claimed_mask & quest.bit()) != 0 {
            assert!(first_res == FeatureClaimResult::AlreadyClaimed);
            assert!(after_first == state);
        }
    }
}
