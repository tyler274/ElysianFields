//! Unified deterministic [`ProgressionStore`], invariant validation, lossless
//! JSON persistence, FNV-1a 64-bit digesting, and showcase driver.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::achievements::{AchievementState, default_achievement_catalog};
use crate::mastery::{
    MAX_MASTERY_LEVEL, MasteryLane, MasteryReward, MasteryTrackState, XP_PER_LEVEL,
};
use crate::quests::{ActiveQuest, QuestCadence, QuestState};
use crate::{
    ColorIdentity, ProgressionEvent, QuestsMasteryError, RewardBundle, Wallet, fnv1a_64_update,
};

/// Current schema version written by [`SaveEnvelope`].
pub const PROFILE_SCHEMA_VERSION: u32 = 1;

/// Maximum serialized progression payload size accepted on decode (512 KiB).
pub const MAX_PROGRESSION_SAVE_BYTES: usize = 512 * 1024;

/// Tamper-evident JSON persistence envelope wrapping a serialized [`ProgressionStore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveEnvelope {
    /// Save schema version (`PROFILE_SCHEMA_VERSION`).
    pub schema_version: u32,
    /// Lossless JSON encoding of [`ProgressionStore`].
    pub payload_json: String,
    /// 64-bit FNV-1a digest over `schema_version` and `payload_json`.
    pub digest: u64,
}

impl SaveEnvelope {
    /// Computes the expected FNV-1a 64-bit digest for `(schema_version, payload_json)`.
    #[must_use]
    pub fn compute_digest(schema_version: u32, payload_json: &str) -> u64 {
        let hash = fnv1a_64_update(
            ef_core::digest::FNV1A_OFFSET_BASIS_64,
            &schema_version.to_le_bytes(),
        );
        fnv1a_64_update(hash, payload_json.as_bytes())
    }
}

/// Deterministic player progression store covering quests, mastery pass, and achievements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionStore {
    /// Stable player identifier.
    pub player_id: String,
    /// Currency and XP wallet balances.
    pub wallet: Wallet,
    /// Active daily/weekly quest log.
    pub quests: QuestState,
    /// 50-level Trailblaze Mastery track state.
    pub mastery: MasteryTrackState,
    /// Achievements unlock ledger with provenance.
    pub achievements: AchievementState,
}

impl ProgressionStore {
    /// Creates a new deterministic progression store initialized for `day_index`.
    pub fn new(
        player_id: impl Into<String>,
        rotation_seed: u64,
        day_index: u64,
    ) -> Result<Self, QuestsMasteryError> {
        let player_id = player_id.into();
        if player_id.trim().is_empty()
            || ef_core::spoiler_norm::strip_control_and_invisible(&player_id)
                .trim()
                .is_empty()
        {
            return Err(QuestsMasteryError::EmptyPlayerId);
        }
        if player_id
            .chars()
            .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        {
            return Err(QuestsMasteryError::InvariantViolation(
                "player_id must not contain control or invisible characters".to_owned(),
            ));
        }
        Ok(Self {
            player_id,
            wallet: Wallet::default(),
            quests: QuestState::new(rotation_seed, day_index),
            mastery: MasteryTrackState::new(),
            achievements: AchievementState::new(),
        })
    }

    /// Deterministically rotates daily and weekly quests to `day_index`.
    pub fn rotate_to_day(&mut self, day_index: u64) -> (bool, bool) {
        self.quests.rotate_to_day(day_index)
    }

    /// Applies a gameplay event to all matching active quests.
    pub fn record_event(&mut self, event: &ProgressionEvent) -> u32 {
        self.quests.record_event(event)
    }

    /// Adds positive progress directly to an active quest (clamped to target).
    pub fn add_quest_progress(
        &mut self,
        quest_id: &str,
        delta: u32,
    ) -> Result<u32, QuestsMasteryError> {
        self.quests.add_quest_progress(quest_id, delta)
    }

    /// Rerolls one eligible daily quest using the daily reroll token.
    pub fn reroll_daily_quest(
        &mut self,
        quest_id: &str,
    ) -> Result<ActiveQuest, QuestsMasteryError> {
        self.quests.reroll_daily(quest_id)
    }

    /// Claims a completed quest once, crediting wallet and applying Mastery XP.
    pub fn claim_quest(&mut self, quest_id: &str) -> Result<RewardBundle, QuestsMasteryError> {
        let reward = self.quests.claim(quest_id)?;
        self.credit_reward(&reward);
        Ok(reward)
    }

    /// Grants positive Mastery XP directly with linear level rollover.
    pub fn grant_mastery_xp(&mut self, amount: u64) -> Result<u8, QuestsMasteryError> {
        if amount == 0 {
            return Err(QuestsMasteryError::ZeroAmount {
                context: "mastery_xp".to_owned(),
            });
        }
        self.wallet.mastery_xp_total = self.wallet.mastery_xp_total.saturating_add(amount);
        Ok(self.mastery.add_xp(amount))
    }

    /// Unlocks the Astral Pass reward lane on the Trailblaze Mastery track.
    pub fn unlock_astral_pass(&mut self) {
        self.mastery.unlock_astral_pass();
    }

    /// Claims a single Mastery reward at `(level, lane)` and credits the wallet.
    pub fn claim_mastery_reward(
        &mut self,
        level: u8,
        lane: MasteryLane,
    ) -> Result<MasteryReward, QuestsMasteryError> {
        let reward = self.mastery.claim_reward(level, lane)?;
        self.credit_reward(&reward.bundle);
        Ok(reward)
    }

    /// Claims every currently unlocked and unclaimed Mastery reward across eligible lanes.
    pub fn claim_all_mastery_rewards(&mut self) -> (RewardBundle, Vec<String>) {
        let (bundle, cosmetics) = self.mastery.claim_all_available();
        self.credit_reward(&bundle);
        (bundle, cosmetics)
    }

    /// Unlocks an achievement once with timestamp and match provenance, crediting rewards.
    pub fn unlock_achievement(
        &mut self,
        achievement_id: &str,
        unlocked_at_unix: u64,
        match_id: &str,
    ) -> Result<RewardBundle, QuestsMasteryError> {
        let reward = self
            .achievements
            .unlock(achievement_id, unlocked_at_unix, match_id)?;
        self.credit_reward(&reward);
        Ok(reward)
    }

    /// Verifies anti-duplicate, bounds, and consistency invariants across the store.
    pub fn validate_invariants(&self) -> Result<(), QuestsMasteryError> {
        if self.player_id.trim().is_empty()
            || ef_core::spoiler_norm::strip_control_and_invisible(&self.player_id)
                .trim()
                .is_empty()
        {
            return Err(QuestsMasteryError::EmptyPlayerId);
        }
        if self
            .player_id
            .chars()
            .any(ef_core::spoiler_norm::is_control_or_invisible_char)
        {
            return Err(QuestsMasteryError::InvariantViolation(
                "player_id must not contain control or invisible characters".to_owned(),
            ));
        }

        validate_quest_list(&self.quests.dailies, QuestCadence::Daily)?;
        validate_quest_list(&self.quests.weeklies, QuestCadence::Weekly)?;

        if self.mastery.level == 0 || self.mastery.level > MAX_MASTERY_LEVEL {
            return Err(QuestsMasteryError::InvalidMasteryLevel {
                level: self.mastery.level,
                max: MAX_MASTERY_LEVEL,
            });
        }
        if self.mastery.level == MAX_MASTERY_LEVEL && self.mastery.xp_into_level != 0 {
            return Err(QuestsMasteryError::InvariantViolation(
                "xp_into_level must be 0 when at MAX_MASTERY_LEVEL".to_owned(),
            ));
        }
        if self.mastery.level < MAX_MASTERY_LEVEL && self.mastery.xp_into_level >= XP_PER_LEVEL {
            return Err(QuestsMasteryError::InvariantViolation(
                "xp_into_level must be strictly below XP_PER_LEVEL".to_owned(),
            ));
        }
        for &lvl in &self.mastery.claimed_free_levels {
            if lvl == 0 || lvl > self.mastery.level {
                return Err(QuestsMasteryError::InvariantViolation(format!(
                    "claimed free level {lvl} exceeds current level {}",
                    self.mastery.level
                )));
            }
        }
        for &lvl in &self.mastery.claimed_astral_levels {
            if !self.mastery.astral_pass_unlocked {
                return Err(QuestsMasteryError::InvariantViolation(
                    "astral reward claimed without astral_pass_unlocked".to_owned(),
                ));
            }
            if lvl == 0 || lvl > self.mastery.level {
                return Err(QuestsMasteryError::InvariantViolation(format!(
                    "claimed astral level {lvl} exceeds current level {}",
                    self.mastery.level
                )));
            }
        }

        let catalog_ids: BTreeSet<String> = default_achievement_catalog()
            .into_iter()
            .map(|a| a.id)
            .collect();
        for (id, unlock) in &self.achievements.unlocked {
            if !catalog_ids.contains(id) {
                return Err(QuestsMasteryError::AchievementNotFound {
                    achievement_id: id.clone(),
                });
            }
            if id != &unlock.achievement_id {
                return Err(QuestsMasteryError::InvariantViolation(format!(
                    "achievement key `{id}` does not match record `{}`",
                    unlock.achievement_id
                )));
            }
            if unlock.match_id.trim().is_empty()
                || ef_core::spoiler_norm::strip_control_and_invisible(&unlock.match_id)
                    .trim()
                    .is_empty()
            {
                return Err(QuestsMasteryError::EmptyMatchProvenance {
                    achievement_id: id.clone(),
                });
            }
            if unlock
                .match_id
                .chars()
                .any(ef_core::spoiler_norm::is_control_or_invisible_char)
            {
                return Err(QuestsMasteryError::InvariantViolation(format!(
                    "achievement `{id}` match_id must not contain control or invisible characters"
                )));
            }
        }

        Ok(())
    }

    /// Serializes the progression store to deterministic, lossless JSON.
    pub fn to_json(&self) -> Result<String, QuestsMasteryError> {
        self.validate_invariants()?;
        serde_json::to_string(self)
            .map_err(|err| QuestsMasteryError::Serialization(err.to_string()))
    }

    /// Deserializes and validates a [`ProgressionStore`] from JSON.
    pub fn from_json(json: &str) -> Result<Self, QuestsMasteryError> {
        if json.len() > MAX_PROGRESSION_SAVE_BYTES {
            return Err(QuestsMasteryError::Serialization(format!(
                "progression JSON payload {} bytes exceeds maximum {MAX_PROGRESSION_SAVE_BYTES}",
                json.len()
            )));
        }
        let store: Self = serde_json::from_str(json)
            .map_err(|err| QuestsMasteryError::Serialization(err.to_string()))?;
        store.validate_invariants()?;
        Ok(store)
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the canonical JSON representation.
    pub fn digest(&self) -> Result<u64, QuestsMasteryError> {
        let json = self.to_json()?;
        Ok(SaveEnvelope::compute_digest(PROFILE_SCHEMA_VERSION, &json))
    }

    /// Wraps this store in a versioned, FNV-1a tamper-evident [`SaveEnvelope`].
    pub fn encode_envelope(&self) -> Result<SaveEnvelope, QuestsMasteryError> {
        let payload_json = self.to_json()?;
        let digest = SaveEnvelope::compute_digest(PROFILE_SCHEMA_VERSION, &payload_json);
        Ok(SaveEnvelope {
            schema_version: PROFILE_SCHEMA_VERSION,
            payload_json,
            digest,
        })
    }

    /// Verifies schema version, FNV-1a digest, and structural invariants of `envelope`.
    pub fn decode_and_verify_envelope(envelope: &SaveEnvelope) -> Result<Self, QuestsMasteryError> {
        if envelope.schema_version != PROFILE_SCHEMA_VERSION {
            return Err(QuestsMasteryError::UnsupportedSchemaVersion {
                version: envelope.schema_version,
            });
        }
        if envelope.payload_json.len() > MAX_PROGRESSION_SAVE_BYTES {
            return Err(QuestsMasteryError::Serialization(format!(
                "progression envelope payload {} bytes exceeds maximum {MAX_PROGRESSION_SAVE_BYTES}",
                envelope.payload_json.len()
            )));
        }
        let actual = SaveEnvelope::compute_digest(envelope.schema_version, &envelope.payload_json);
        if actual != envelope.digest {
            return Err(QuestsMasteryError::DigestMismatch {
                expected: envelope.digest,
                actual,
            });
        }
        Self::from_json(&envelope.payload_json)
    }

    fn credit_reward(&mut self, bundle: &RewardBundle) {
        self.wallet.apply_bundle(bundle);
        if bundle.mastery_xp > 0 {
            let _ = self.mastery.add_xp(u64::from(bundle.mastery_xp));
        }
    }
}

fn validate_quest_list(
    quests: &[ActiveQuest],
    expected_cadence: QuestCadence,
) -> Result<(), QuestsMasteryError> {
    let mut seen = BTreeSet::new();
    for quest in quests {
        if quest.cadence != expected_cadence {
            return Err(QuestsMasteryError::InvariantViolation(format!(
                "quest `{}` has cadence {:?}, expected {:?}",
                quest.id, quest.cadence, expected_cadence
            )));
        }
        if !seen.insert(quest.id.as_str()) {
            return Err(QuestsMasteryError::InvariantViolation(format!(
                "duplicate active quest `{}`",
                quest.id
            )));
        }
        if quest.target == 0 {
            return Err(QuestsMasteryError::InvariantViolation(format!(
                "quest `{}` has zero target",
                quest.id
            )));
        }
        if quest.progress > quest.target {
            return Err(QuestsMasteryError::InvariantViolation(format!(
                "quest `{}` progress {} exceeds target {}",
                quest.id, quest.progress, quest.target
            )));
        }
        if quest.claimed && !quest.is_complete() {
            return Err(QuestsMasteryError::InvariantViolation(format!(
                "quest `{}` is marked claimed while incomplete ({}/{})",
                quest.id, quest.progress, quest.target
            )));
        }
    }
    Ok(())
}

/// Deterministic summary emitted by [`showcase_quests_mastery_pass`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestsMasteryShowcase {
    /// Player identifier simulated in the showcase.
    pub player_id: String,
    /// Number of active daily quests.
    pub daily_count: usize,
    /// Number of active weekly quests.
    pub weekly_count: usize,
    /// Quest ID rerolled during the showcase.
    pub rerolled_quest_id: String,
    /// Quest IDs claimed during the showcase.
    pub claimed_quest_ids: Vec<String>,
    /// Final Trailblaze Mastery level reached.
    pub mastery_level: u8,
    /// Total cosmetics unlocked via mastery claims.
    pub unlocked_cosmetics_count: usize,
    /// Total achievements unlocked.
    pub unlocked_achievements_count: usize,
    /// Final Stellar Jade balance.
    pub stellar_jades: u64,
    /// Final Cosmetic Token balance.
    pub cosmetic_tokens: u64,
    /// Tamper-evident FNV-1a 64-bit digest of the final profile.
    pub profile_digest: u64,
    /// Whether lossless envelope round-trip verification succeeded.
    pub roundtrip_verified: bool,
}

/// Runs a deterministic end-to-end progression showcase covering quests,
/// rerolls, rotation, 50-level mastery pass claims, achievements, and persistence.
pub fn showcase_quests_mastery_pass() -> Result<QuestsMasteryShowcase, QuestsMasteryError> {
    let mut store = ProgressionStore::new("trailblazer_stelle", 0x51_55_45_53_54, 1)?;
    let first_daily = store.quests.dailies[0].id.clone();
    let rerolled = store.reroll_daily_quest(&first_daily)?;

    store.record_event(&ProgressionEvent::PlayLands { count: 100 });
    store.record_event(&ProgressionEvent::CastCommander { count: 5 });
    store.record_event(&ProgressionEvent::CompleteCommanderPod { won: true });
    store.record_event(&ProgressionEvent::CompleteCommanderPod { won: true });
    store.record_event(&ProgressionEvent::CompleteCommanderPod { won: true });
    store.record_event(&ProgressionEvent::CastSpellsOfColor {
        color: ColorIdentity::Blue,
        count: 50,
    });
    store.record_event(&ProgressionEvent::CastSpellsOfColor {
        color: ColorIdentity::Red,
        count: 50,
    });
    store.record_event(&ProgressionEvent::CastSpellsOfColor {
        color: ColorIdentity::Black,
        count: 50,
    });
    store.record_event(&ProgressionEvent::CombatDamage { amount: 250 });
    store.record_event(&ProgressionEvent::CompleteRoguelikeStage { count: 12 });
    store.record_event(&ProgressionEvent::PlayStoryChapter { count: 6 });
    store.record_event(&ProgressionEvent::CompleteLimitedEvent { count: 2 });

    let claimable: Vec<String> = store
        .quests
        .dailies
        .iter()
        .chain(store.quests.weeklies.iter())
        .filter(|q| q.is_complete())
        .map(|q| q.id.clone())
        .collect();
    for quest_id in &claimable {
        let _ = store.claim_quest(quest_id)?;
    }

    store.unlock_astral_pass();
    let _ = store.grant_mastery_xp(12_500)?;
    let _ = store.claim_all_mastery_rewards();

    let _ = store.unlock_achievement("ach_cmd_first_victory", 1_760_000_001, "pod-001")?;
    let _ = store.unlock_achievement("ach_story_herta_clear", 1_760_000_120, "story-herta-1")?;
    let _ = store.unlock_achievement("ach_rogue_first_clear", 1_760_000_240, "rogue-run-7")?;

    let envelope = store.encode_envelope()?;
    let decoded = ProgressionStore::decode_and_verify_envelope(&envelope)?;
    let roundtrip_verified = decoded == store;

    Ok(QuestsMasteryShowcase {
        player_id: store.player_id,
        daily_count: store.quests.dailies.len(),
        weekly_count: store.quests.weeklies.len(),
        rerolled_quest_id: rerolled.id,
        claimed_quest_ids: claimable,
        mastery_level: store.mastery.level,
        unlocked_cosmetics_count: store.mastery.unlocked_cosmetics.len(),
        unlocked_achievements_count: store.achievements.unlocked.len(),
        stellar_jades: store.wallet.stellar_jades,
        cosmetic_tokens: store.wallet.cosmetic_tokens,
        profile_digest: envelope.digest,
        roundtrip_verified,
    })
}

/// Returns [`showcase_quests_mastery_pass`] encoded as pretty JSON.
pub fn showcase_quests_mastery_pass_json() -> Result<String, QuestsMasteryError> {
    let report = showcase_quests_mastery_pass()?;
    serde_json::to_string_pretty(&report)
        .map_err(|err| QuestsMasteryError::Serialization(err.to_string()))
}
