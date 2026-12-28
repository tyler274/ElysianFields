//! Deterministic daily/weekly quests, 50-level Trailblaze Mastery track,
//! achievements catalog, and tamper-evident JSON progression store.
//!
//! Designed to be completely `wasm32-unknown-unknown`-clean: zero `std::net`,
//! zero filesystem I/O, zero wall-clock calls, and `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

pub mod achievements;
pub mod lapidary_and_draft_tracks;
pub mod mastery;
pub mod quest_progress_and_reward_claim_bounds;
pub mod quests;
pub mod store;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use achievements::{
    AchievementCategory, AchievementDefinition, AchievementState, AchievementUnlock,
    default_achievement_catalog,
};
pub use lapidary_and_draft_tracks::{
    DraftMilestone, DraftMilestoneKind, INTAGLIO_XP_PER_LEVEL, IntaglioMasteryTier,
    IntaglioRewardKind, LapidaryDraftProgressionState, LapidaryQuest, LapidaryQuestCadence,
    LapidaryQuestKind, LapidaryTrackError, LapidaryTrackEvent, LearnedDesignReward,
    MAX_INTAGLIO_MASTERY_LEVEL, SpectacleAchievement, SpectacleAchievementKind, apply_xp_monotonic,
    competitive_power_bonus_bps, default_draft_and_pod_milestones, default_intaglio_mastery_track,
    default_lapidary_daily_quests, default_lapidary_weekly_quests, default_spectacle_achievements,
    mastery_level_for_xp, reward_gates_starter_deck,
};
pub use mastery::{
    MAX_MASTERY_LEVEL, MasteryLane, MasteryReward, MasteryTier, MasteryTrackState, XP_PER_LEVEL,
    default_mastery_track,
};
pub use quest_progress_and_reward_claim_bounds::{
    MASTERY_VALID_TIER_MASK, MasteryClaimLedger, QUEST_MASTERY_BOUNDS_KANI_HARNESS_COUNT,
    QuestClaimBoundsError, QuestProgressRecord, clamp_quest_progress_pure,
    is_quest_milestone_unlocked_pure, quest_can_claim_pure, quest_claim_receipt_digest,
    tier_bit_pure, try_claim_mastery_mask_pure, try_claim_quest_pure, unlocked_tier_for_xp_pure,
};
pub use quests::{
    ActiveQuest, ColorIdentity, DAILY_QUEST_SLOTS, DEFAULT_DAILY_REROLLS, QuestCadence, QuestKind,
    QuestState, QuestTemplate, WEEKLY_QUEST_SLOTS, default_daily_quest_templates,
    default_weekly_quest_templates,
};
pub use store::{
    PROFILE_SCHEMA_VERSION, ProgressionStore, QuestsMasteryShowcase, SaveEnvelope,
    showcase_quests_mastery_pass, showcase_quests_mastery_pass_json,
};

/// Canonical 64-bit FNV-1a helpers re-exported from `ef-core`.
pub use ef_core::digest::{fnv1a_64, fnv1a_64_update};

/// Reward currency and progression balances tracked on a player profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wallet {
    /// Premium/event currency earned from quests, mastery, and achievements.
    pub stellar_jades: u64,
    /// Cumulative mastery XP applied to the Trailblaze Mastery track.
    pub mastery_xp_total: u64,
    /// Redeemable cosmetic tokens for sleeves, playmats, avatars, and titles.
    pub cosmetic_tokens: u64,
}

impl Wallet {
    /// Adds a reward bundle to this wallet using saturating arithmetic.
    pub fn apply_bundle(&mut self, bundle: &RewardBundle) {
        self.stellar_jades = self
            .stellar_jades
            .saturating_add(u64::from(bundle.stellar_jades));
        self.mastery_xp_total = self
            .mastery_xp_total
            .saturating_add(u64::from(bundle.mastery_xp));
        self.cosmetic_tokens = self
            .cosmetic_tokens
            .saturating_add(u64::from(bundle.cosmetic_tokens));
    }
}

/// Reward bundle granted by completing quests, mastery tiers, or achievements.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewardBundle {
    /// Stellar Jades awarded.
    pub stellar_jades: u32,
    /// Trailblaze Mastery XP awarded.
    pub mastery_xp: u32,
    /// Cosmetic tokens awarded.
    pub cosmetic_tokens: u32,
}

impl RewardBundle {
    /// Constructs a new reward bundle.
    #[must_use]
    pub const fn new(stellar_jades: u32, mastery_xp: u32, cosmetic_tokens: u32) -> Self {
        Self {
            stellar_jades,
            mastery_xp,
            cosmetic_tokens,
        }
    }

    /// Returns `true` when every reward amount in the bundle is zero.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.stellar_jades == 0 && self.mastery_xp == 0 && self.cosmetic_tokens == 0
    }
}

/// Typed cosmetic reference unlocked by the Trailblaze Mastery track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CosmeticSlot {
    /// Card sleeve skin.
    Sleeve,
    /// Tabletop playmat surface.
    Playmat,
    /// Player profile avatar.
    Avatar,
    /// Displayable honorific title.
    Title,
}

/// Gameplay event emitted by match, campaign, roguelike, or limited engines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ProgressionEvent {
    /// Played one or more land cards.
    PlayLands {
        /// Number of lands played (`>= 1` to advance).
        count: u32,
    },
    /// Cast a commander from the command zone.
    CastCommander {
        /// Number of commander casts (`>= 1` to advance).
        count: u32,
    },
    /// Completed a Commander pod (optionally winning).
    CompleteCommanderPod {
        /// Whether the player won the pod.
        won: bool,
    },
    /// Cast spells belonging to a specific color identity.
    CastSpellsOfColor {
        /// Color identity of the cast spells.
        color: ColorIdentity,
        /// Number of spells cast.
        count: u32,
    },
    /// Dealt combat damage to opponents.
    CombatDamage {
        /// Total combat damage dealt.
        amount: u32,
    },
    /// Cleared one or more stages in the Divergent Roguelike mode.
    CompleteRoguelikeStage {
        /// Number of stages cleared.
        count: u32,
    },
    /// Completed one or more HSR Story campaign chapters.
    PlayStoryChapter {
        /// Number of chapters played/completed.
        count: u32,
    },
    /// Completed a Draft or Sealed limited event.
    CompleteLimitedEvent {
        /// Number of limited events completed.
        count: u32,
    },
}

/// Typed errors emitted by [`ProgressionStore`] and its sub-modules.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum QuestsMasteryError {
    /// Player identifier must be non-empty.
    #[error("player_id must not be empty")]
    EmptyPlayerId,

    /// Requested quest was not found in the active list.
    #[error("quest `{quest_id}` not found")]
    QuestNotFound {
        /// Missing quest identifier.
        quest_id: String,
    },

    /// Quest has not yet reached its completion target and cannot be claimed.
    #[error("quest `{quest_id}` is incomplete ({progress}/{target})")]
    QuestIncomplete {
        /// Target quest identifier.
        quest_id: String,
        /// Current progress count.
        progress: u32,
        /// Required target count.
        target: u32,
    },

    /// Quest reward has already been claimed.
    #[error("quest `{quest_id}` reward has already been claimed")]
    QuestAlreadyClaimed {
        /// Already-claimed quest identifier.
        quest_id: String,
    },

    /// No daily rerolls remain for the current day index.
    #[error("no daily rerolls remaining for day {day_index}")]
    NoRerollsRemaining {
        /// Active day index.
        day_index: u64,
    },

    /// Completed or claimed quests cannot be rerolled.
    #[error("quest `{quest_id}` cannot be rerolled once completed or claimed")]
    QuestNotRerollable {
        /// Target quest identifier.
        quest_id: String,
    },

    /// Only daily quests are eligible for the daily reroll token.
    #[error("quest `{quest_id}` is a weekly quest and cannot use the daily reroll")]
    CannotRerollWeekly {
        /// Target weekly quest identifier.
        quest_id: String,
    },

    /// Rotation attempted with no eligible replacement template.
    #[error("no replacement template available for quest `{quest_id}`")]
    NoReplacementQuest {
        /// Quest that could not be replaced.
        quest_id: String,
    },

    /// Requested mastery level is outside `1..=MAX_MASTERY_LEVEL`.
    #[error("invalid mastery level {level}; expected 1..={max}")]
    InvalidMasteryLevel {
        /// Supplied level.
        level: u8,
        /// Maximum valid level.
        max: u8,
    },

    /// Player has not reached the requested mastery level.
    #[error("mastery level {requested} is locked (current level {current})")]
    MasteryLevelLocked {
        /// Requested level.
        requested: u8,
        /// Current unlocked level.
        current: u8,
    },

    /// Attempted to claim an Astral lane reward without owning the Astral Pass.
    #[error("astral pass is required to claim astral reward at level {level}")]
    AstralPassRequired {
        /// Target mastery level.
        level: u8,
    },

    /// Mastery reward for the given level and lane was already claimed.
    #[error("mastery reward at level {level} ({lane:?}) is already claimed")]
    MasteryRewardAlreadyClaimed {
        /// Target mastery level.
        level: u8,
        /// Target lane.
        lane: MasteryLane,
    },

    /// Mastery reward claim referenced a level with no reward in that lane.
    #[error("no mastery reward configured at level {level} ({lane:?})")]
    MasteryRewardNotFound {
        /// Target mastery level.
        level: u8,
        /// Target lane.
        lane: MasteryLane,
    },

    /// Requested achievement does not exist in the catalog.
    #[error("achievement `{achievement_id}` not found")]
    AchievementNotFound {
        /// Missing achievement identifier.
        achievement_id: String,
    },

    /// Achievement was already unlocked (anti-duplicate invariant).
    #[error("achievement `{achievement_id}` is already unlocked")]
    AchievementAlreadyUnlocked {
        /// Duplicate achievement identifier.
        achievement_id: String,
    },

    /// Unlock provenance match identifier must be non-empty.
    #[error("match_id provenance must not be empty for achievement `{achievement_id}`")]
    EmptyMatchProvenance {
        /// Target achievement identifier.
        achievement_id: String,
    },

    /// Zero delta rejected where strictly positive progress/XP is required.
    #[error("amount must be greater than zero for `{context}`")]
    ZeroAmount {
        /// Operation label.
        context: String,
    },

    /// Persisted state violated one or more structural invariants.
    #[error("progression invariant violation: {0}")]
    InvariantViolation(String),

    /// Envelope schema version is unsupported.
    #[error("unsupported progression schema version {version}")]
    UnsupportedSchemaVersion {
        /// Unrecognized schema version.
        version: u32,
    },

    /// Envelope FNV-1a digest did not match the recomputed digest.
    #[error("progression digest mismatch: expected {expected:#018x}, actual {actual:#018x}")]
    DigestMismatch {
        /// Digest recorded in envelope.
        expected: u64,
        /// Recomputed digest.
        actual: u64,
    },

    /// JSON serialization or deserialization failed.
    #[error("progression serialization error: {0}")]
    Serialization(String),
}
