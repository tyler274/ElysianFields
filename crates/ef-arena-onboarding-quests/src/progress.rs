use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::types::{GameModeId, LessonNode, MechanicTag, OnboardingCatalog, OnboardingReward};

/// Typed errors emitted by onboarding progression and validation.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OnboardingError {
    #[error("unknown lesson id: {0}")]
    UnknownLesson(String),
    #[error("unknown challenge id: {0}")]
    UnknownChallenge(String),
    #[error("unknown reward id: {0}")]
    UnknownReward(String),
    #[error("unknown starter deck id: {0}")]
    UnknownStarterDeck(String),
    #[error("reward not yet earned: {0}")]
    RewardNotEarned(String),
    #[error("unsupported schema version: {0}")]
    UnsupportedSchemaVersion(u32),
    #[error("invalid skip latency for veteran skip path: {0}ms")]
    InvalidSkipLatency(u32),
    #[error("invalid completion counter: {field} has {actual} expected {expected}")]
    CounterMismatch {
        field: &'static str,
        actual: usize,
        expected: usize,
    },
    #[error("json serialization error: {0}")]
    Json(String),
}

/// Lifecycle state of a player's onboarding track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnboardingStatus {
    NotStarted,
    InProgress,
    Completed,
    SkippedVeteran,
}

/// Outcome returned when claiming an onboarding reward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimOutcome {
    Claimed(OnboardingReward),
    AlreadyClaimed,
}

/// Outcome returned when recording a lesson completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionOutcome {
    pub lesson_id: String,
    pub newly_completed: bool,
    pub challenge_completed: bool,
    pub newly_unlocked_modes: Vec<GameModeId>,
}

/// Persistent save/resume state for the 5-Color HSR Trailblazer onboarding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingProgress {
    pub schema_version: u32,
    pub player_id: String,
    pub status: OnboardingStatus,
    pub skip_latency_ms: u32,
    pub completed_lessons: BTreeSet<String>,
    pub completed_challenges: BTreeSet<String>,
    pub claimed_rewards: BTreeSet<String>,
    pub granted_starter_decks: BTreeSet<String>,
    pub total_mastery_xp_claimed: u32,
    pub total_wildcards_common: u32,
    pub total_wildcards_uncommon: u32,
    pub total_wildcards_rare: u32,
    pub total_wildcards_mythic: u32,
}

impl OnboardingProgress {
    /// Start a fresh onboarding save for `player_id`.
    #[must_use]
    pub fn new(player_id: impl Into<String>) -> Self {
        Self {
            schema_version: 1,
            player_id: player_id.into(),
            status: OnboardingStatus::NotStarted,
            skip_latency_ms: 0,
            completed_lessons: BTreeSet::new(),
            completed_challenges: BTreeSet::new(),
            claimed_rewards: BTreeSet::new(),
            granted_starter_decks: BTreeSet::new(),
            total_mastery_xp_claimed: 0,
            total_wildcards_common: 0,
            total_wildcards_uncommon: 0,
            total_wildcards_rare: 0,
            total_wildcards_mythic: 0,
        }
    }

    /// Record completion of a lesson or mentor duel finale.
    ///
    /// Idempotent if called repeatedly for the same lesson ID.
    pub fn record_lesson_completion(
        &mut self,
        catalog: &OnboardingCatalog,
        lesson_id: &str,
    ) -> Result<CompletionOutcome, OnboardingError> {
        let Some(lesson) = catalog.find_lesson(lesson_id) else {
            return Err(OnboardingError::UnknownLesson(lesson_id.to_owned()));
        };
        let before_modes = self.unlocked_modes(catalog);
        let newly_completed = self.completed_lessons.insert(lesson.lesson_id.clone());

        let mut challenge_completed = false;
        if let Some(challenge) = catalog.find_challenge(&lesson.challenge_id) {
            let all_done = challenge
                .lessons
                .iter()
                .all(|node| self.completed_lessons.contains(&node.lesson_id));
            if all_done {
                challenge_completed = self
                    .completed_challenges
                    .insert(challenge.challenge_id.clone());
                self.granted_starter_decks
                    .insert(challenge.starter_deck_id.clone());
            }
        }

        if self.status != OnboardingStatus::SkippedVeteran {
            let all_challenges_done = catalog
                .challenges
                .iter()
                .all(|c| self.completed_challenges.contains(&c.challenge_id));
            self.status = if all_challenges_done {
                OnboardingStatus::Completed
            } else {
                OnboardingStatus::InProgress
            };
        }

        let after_modes = self.unlocked_modes(catalog);
        let newly_unlocked_modes = after_modes
            .into_iter()
            .filter(|mode| !before_modes.contains(mode))
            .collect();

        Ok(CompletionOutcome {
            lesson_id: lesson.lesson_id.clone(),
            newly_completed,
            challenge_completed,
            newly_unlocked_modes,
        })
    }

    /// Veteran 0 ms fast-path skip: immediately grants all 5 starter decks
    /// and marks the player as `SkippedVeteran` without blocking access to modes.
    pub fn skip_tutorial(&mut self, catalog: &OnboardingCatalog) -> usize {
        self.status = OnboardingStatus::SkippedVeteran;
        self.skip_latency_ms = 0;
        for challenge in &catalog.challenges {
            self.granted_starter_decks
                .insert(challenge.starter_deck_id.clone());
        }
        self.granted_starter_decks.len()
    }

    /// Check whether a reward has been earned (either through completion or veteran skip for starter decks).
    #[must_use]
    pub fn is_reward_earned(&self, catalog: &OnboardingCatalog, reward_id: &str) -> bool {
        for challenge in &catalog.challenges {
            if challenge.challenge_reward_id == reward_id {
                return self.completed_challenges.contains(&challenge.challenge_id);
            }
            if challenge.lessons.iter().any(|lesson| {
                lesson.reward_id == reward_id && self.completed_lessons.contains(&lesson.lesson_id)
            }) {
                return true;
            }
        }
        false
    }

    /// Idempotent reward claiming. Guarantees zero double-claims.
    pub fn claim_reward(
        &mut self,
        catalog: &OnboardingCatalog,
        reward_id: &str,
    ) -> Result<ClaimOutcome, OnboardingError> {
        let Some(reward) = catalog.find_reward(reward_id) else {
            return Err(OnboardingError::UnknownReward(reward_id.to_owned()));
        };
        if self.claimed_rewards.contains(reward_id) {
            return Ok(ClaimOutcome::AlreadyClaimed);
        }
        if !self.is_reward_earned(catalog, reward_id) {
            return Err(OnboardingError::RewardNotEarned(reward_id.to_owned()));
        }

        self.claimed_rewards.insert(reward.reward_id.clone());
        if let Some(deck_id) = &reward.starter_deck_id {
            self.granted_starter_decks.insert(deck_id.clone());
        }
        self.total_mastery_xp_claimed = self
            .total_mastery_xp_claimed
            .saturating_add(reward.mastery_xp);
        self.total_wildcards_common = self
            .total_wildcards_common
            .saturating_add(reward.wildcard_common);
        self.total_wildcards_uncommon = self
            .total_wildcards_uncommon
            .saturating_add(reward.wildcard_uncommon);
        self.total_wildcards_rare = self
            .total_wildcards_rare
            .saturating_add(reward.wildcard_rare);
        self.total_wildcards_mythic = self
            .total_wildcards_mythic
            .saturating_add(reward.wildcard_mythic);

        Ok(ClaimOutcome::Claimed(reward.clone()))
    }

    /// Evaluate whether `mode` is unlocked under the current progress state.
    #[must_use]
    pub fn is_mode_unlocked(&self, catalog: &OnboardingCatalog, mode: GameModeId) -> bool {
        let Some(gate) = catalog.unlock_gates.iter().find(|g| g.mode == mode) else {
            return false;
        };
        if self.status == OnboardingStatus::SkippedVeteran && gate.allow_veteran_skip {
            return true;
        }
        let challenges_done = u32::try_from(self.completed_challenges.len()).unwrap_or(u32::MAX);
        let lessons_done = u32::try_from(self.completed_lessons.len()).unwrap_or(u32::MAX);
        challenges_done >= gate.required_challenges_completed
            && lessons_done >= gate.required_lessons_completed
    }

    /// Return all currently unlocked modes in deterministic order.
    #[must_use]
    pub fn unlocked_modes(&self, catalog: &OnboardingCatalog) -> Vec<GameModeId> {
        let mut out: Vec<GameModeId> = catalog
            .unlock_gates
            .iter()
            .filter(|g| self.is_mode_unlocked(catalog, g.mode))
            .map(|g| g.mode)
            .collect();
        out.sort();
        out
    }

    /// Return all distinct mechanic tags learned from completed lessons.
    #[must_use]
    pub fn unlocked_mechanics(&self, catalog: &OnboardingCatalog) -> BTreeSet<MechanicTag> {
        let mut tags = BTreeSet::new();
        for challenge in &catalog.challenges {
            for lesson in &challenge.lessons {
                if self.completed_lessons.contains(&lesson.lesson_id) {
                    tags.extend(lesson.mechanic_tags.iter().copied());
                }
            }
        }
        tags
    }

    /// Next uncompleted lesson in canonical WUBRG order, if any.
    #[must_use]
    pub fn next_recommended_lesson<'a>(
        &self,
        catalog: &'a OnboardingCatalog,
    ) -> Option<&'a LessonNode> {
        if self.status == OnboardingStatus::SkippedVeteran {
            return None;
        }
        catalog
            .challenges
            .iter()
            .flat_map(|c| c.lessons.iter())
            .find(|lesson| !self.completed_lessons.contains(&lesson.lesson_id))
    }

    /// Completion percentage expressed in integer basis points (0..=10_000).
    #[must_use]
    pub fn completion_bps(&self, catalog: &OnboardingCatalog) -> u32 {
        let total = catalog.total_node_count();
        if total == 0 {
            return 0;
        }
        let done = self.completed_lessons.len().min(total);
        u32::try_from((done.saturating_mul(10_000)) / total).unwrap_or(10_000)
    }

    /// Validate persisted state against `catalog`, rejecting tampered/unknown IDs.
    pub fn validate(&self, catalog: &OnboardingCatalog) -> Result<(), OnboardingError> {
        if self.schema_version != catalog.schema_version {
            return Err(OnboardingError::UnsupportedSchemaVersion(
                self.schema_version,
            ));
        }
        if self.status == OnboardingStatus::SkippedVeteran && self.skip_latency_ms != 0 {
            return Err(OnboardingError::InvalidSkipLatency(self.skip_latency_ms));
        }
        for lesson_id in &self.completed_lessons {
            if catalog.find_lesson(lesson_id).is_none() {
                return Err(OnboardingError::UnknownLesson(lesson_id.clone()));
            }
        }
        for challenge_id in &self.completed_challenges {
            let Some(challenge) = catalog.find_challenge(challenge_id) else {
                return Err(OnboardingError::UnknownChallenge(challenge_id.clone()));
            };
            let done_in_challenge = challenge
                .lessons
                .iter()
                .filter(|node| self.completed_lessons.contains(&node.lesson_id))
                .count();
            if done_in_challenge < challenge.lessons.len() {
                return Err(OnboardingError::CounterMismatch {
                    field: "completed_challenges",
                    actual: done_in_challenge,
                    expected: challenge.lessons.len(),
                });
            }
        }
        for reward_id in &self.claimed_rewards {
            if catalog.find_reward(reward_id).is_none() {
                return Err(OnboardingError::UnknownReward(reward_id.clone()));
            }
            if !self.is_reward_earned(catalog, reward_id) {
                return Err(OnboardingError::RewardNotEarned(reward_id.clone()));
            }
        }
        for deck_id in &self.granted_starter_decks {
            if !catalog.contains_starter_deck(deck_id) {
                return Err(OnboardingError::UnknownStarterDeck(deck_id.clone()));
            }
        }
        if self.completed_challenges.len() > catalog.challenges.len() {
            return Err(OnboardingError::CounterMismatch {
                field: "completed_challenges",
                actual: self.completed_challenges.len(),
                expected: catalog.challenges.len(),
            });
        }
        Ok(())
    }

    /// Serialize progress deterministically to JSON.
    pub fn to_json(&self) -> Result<String, OnboardingError> {
        serde_json::to_string_pretty(self).map_err(|err| OnboardingError::Json(err.to_string()))
    }

    /// Deserialize and validate progress from JSON.
    pub fn from_json(json: &str, catalog: &OnboardingCatalog) -> Result<Self, OnboardingError> {
        let progress: Self =
            serde_json::from_str(json).map_err(|err| OnboardingError::Json(err.to_string()))?;
        progress.validate(catalog)?;
        Ok(progress)
    }

    /// Compute a canonical 64-bit FNV-1a digest over all progress state.
    #[must_use]
    pub fn fnv1a64_digest(&self) -> u64 {
        let mut hash = ef_core::digest::FNV1A_OFFSET_BASIS_64;
        hash_u32(&mut hash, self.schema_version);
        hash_bytes(&mut hash, self.player_id.as_bytes());
        let status_byte = match self.status {
            OnboardingStatus::NotStarted => 0u8,
            OnboardingStatus::InProgress => 1u8,
            OnboardingStatus::Completed => 2u8,
            OnboardingStatus::SkippedVeteran => 3u8,
        };
        hash_bytes(&mut hash, &[status_byte]);
        hash_u32(&mut hash, self.skip_latency_ms);
        hash_set(&mut hash, &self.completed_lessons);
        hash_set(&mut hash, &self.completed_challenges);
        hash_set(&mut hash, &self.claimed_rewards);
        hash_set(&mut hash, &self.granted_starter_decks);
        hash_u32(&mut hash, self.total_mastery_xp_claimed);
        hash_u32(&mut hash, self.total_wildcards_common);
        hash_u32(&mut hash, self.total_wildcards_uncommon);
        hash_u32(&mut hash, self.total_wildcards_rare);
        hash_u32(&mut hash, self.total_wildcards_mythic);
        hash
    }

    /// Hex-encoded 16-char lowercase FNV-1a 64-bit digest.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        format!("{:016x}", self.fnv1a64_digest())
    }
}

fn hash_bytes(hash: &mut u64, bytes: &[u8]) {
    *hash = ef_core::digest::fnv1a_64_update(*hash, bytes);
    *hash = ef_core::digest::fnv1a_64_update(*hash, &[0xff]);
}

fn hash_u32(hash: &mut u64, value: u32) {
    hash_bytes(hash, &value.to_le_bytes());
}

fn hash_set(hash: &mut u64, set: &BTreeSet<String>) {
    hash_u32(hash, u32::try_from(set.len()).unwrap_or(u32::MAX));
    for item in set {
        hash_bytes(hash, item.as_bytes());
    }
}
