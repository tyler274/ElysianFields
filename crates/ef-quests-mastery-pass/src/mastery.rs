//! 50-level Trailblaze Mastery track with linear XP curve, free & astral
//! reward lanes, cosmetic unlock references, and claim-all helper.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{CosmeticSlot, QuestsMasteryError, RewardBundle};

/// Maximum level achievable on the Trailblaze Mastery track.
pub const MAX_MASTERY_LEVEL: u8 = 50;

/// Linear XP required to advance one level on the Trailblaze Mastery track.
pub const XP_PER_LEVEL: u64 = 1_000;

/// Reward lane on the Trailblaze Mastery track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MasteryLane {
    /// Available to every player.
    Free,
    /// Requires the Astral Pass unlock.
    Astral,
}

/// Reward granted at a specific mastery level and lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasteryReward {
    /// Currency and XP bundle granted (excluding self-referencing XP).
    pub bundle: RewardBundle,
    /// Optional cosmetic unlocked at this tier (`sleeve:*`, `playmat:*`, `avatar:*`, `title:*`).
    pub cosmetic_unlock_id: Option<String>,
    /// Cosmetic category slot when `cosmetic_unlock_id` is `Some`.
    pub cosmetic_slot: Option<CosmeticSlot>,
}

/// One level entry on the 50-level Trailblaze Mastery track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasteryTier {
    /// Level index in `1..=50`.
    pub level: u8,
    /// Free-lane reward (present on every tier).
    pub free_reward: MasteryReward,
    /// Astral-lane reward (present on every tier).
    pub astral_reward: MasteryReward,
}

/// Mutable state for a player's Trailblaze Mastery progression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MasteryTrackState {
    /// Current mastery level (`1..=50`).
    pub level: u8,
    /// XP accumulated within the current level (`0..XP_PER_LEVEL` while below max level).
    pub xp_into_level: u64,
    /// Lifetime XP credited to this track.
    pub lifetime_xp: u64,
    /// Whether the Astral reward lane is unlocked.
    pub astral_pass_unlocked: bool,
    /// Claimed free-lane levels.
    pub claimed_free_levels: BTreeSet<u8>,
    /// Claimed astral-lane levels.
    pub claimed_astral_levels: BTreeSet<u8>,
    /// Cosmetic IDs unlocked from claimed mastery rewards.
    pub unlocked_cosmetics: BTreeSet<String>,
}

impl Default for MasteryTrackState {
    fn default() -> Self {
        Self::new()
    }
}

impl MasteryTrackState {
    /// Initializes a new Trailblaze Mastery track at level 1 with 0 XP.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            level: 1,
            xp_into_level: 0,
            lifetime_xp: 0,
            astral_pass_unlocked: false,
            claimed_free_levels: BTreeSet::new(),
            claimed_astral_levels: BTreeSet::new(),
            unlocked_cosmetics: BTreeSet::new(),
        }
    }

    /// Adds positive XP with linear rollover across up to [`MAX_MASTERY_LEVEL`].
    ///
    /// Returns the number of levels gained. Once level [`MAX_MASTERY_LEVEL`] is
    /// reached, `xp_into_level` saturates at `0` while `lifetime_xp` continues
    /// tracking earned XP.
    pub fn add_xp(&mut self, amount: u64) -> u8 {
        if amount == 0 {
            return 0;
        }
        self.lifetime_xp = self.lifetime_xp.saturating_add(amount);
        if self.level >= MAX_MASTERY_LEVEL {
            self.level = MAX_MASTERY_LEVEL;
            self.xp_into_level = 0;
            return 0;
        }

        let total = self.xp_into_level.saturating_add(amount);
        let levels_to_gain = total / XP_PER_LEVEL;
        let max_gain = u64::from(MAX_MASTERY_LEVEL.saturating_sub(self.level));
        let applied_gain = levels_to_gain.min(max_gain);
        self.level = self.level.saturating_add(applied_gain as u8);
        if self.level >= MAX_MASTERY_LEVEL {
            self.xp_into_level = 0;
        } else {
            self.xp_into_level = total % XP_PER_LEVEL;
        }
        applied_gain as u8
    }

    /// Unlocks the Astral reward lane.
    pub fn unlock_astral_pass(&mut self) {
        self.astral_pass_unlocked = true;
    }

    /// Claims one mastery reward for the given `level` and `lane`.
    pub fn claim_reward(
        &mut self,
        level: u8,
        lane: MasteryLane,
    ) -> Result<MasteryReward, QuestsMasteryError> {
        if level == 0 || level > MAX_MASTERY_LEVEL {
            return Err(QuestsMasteryError::InvalidMasteryLevel {
                level,
                max: MAX_MASTERY_LEVEL,
            });
        }
        if level > self.level {
            return Err(QuestsMasteryError::MasteryLevelLocked {
                requested: level,
                current: self.level,
            });
        }
        if lane == MasteryLane::Astral && !self.astral_pass_unlocked {
            return Err(QuestsMasteryError::AstralPassRequired { level });
        }

        let already_claimed = match lane {
            MasteryLane::Free => self.claimed_free_levels.contains(&level),
            MasteryLane::Astral => self.claimed_astral_levels.contains(&level),
        };
        if already_claimed {
            return Err(QuestsMasteryError::MasteryRewardAlreadyClaimed { level, lane });
        }

        let track = default_mastery_track();
        let tier = track
            .into_iter()
            .find(|t| t.level == level)
            .ok_or(QuestsMasteryError::MasteryRewardNotFound { level, lane })?;
        let reward = match lane {
            MasteryLane::Free => tier.free_reward,
            MasteryLane::Astral => tier.astral_reward,
        };

        match lane {
            MasteryLane::Free => {
                self.claimed_free_levels.insert(level);
            }
            MasteryLane::Astral => {
                self.claimed_astral_levels.insert(level);
            }
        }
        if let Some(ref cosmetic_id) = reward.cosmetic_unlock_id {
            self.unlocked_cosmetics.insert(cosmetic_id.clone());
        }
        Ok(reward)
    }

    /// Claims every eligible unclaimed reward across unlocked levels and lanes.
    /// Returns the aggregated currency bundle and newly unlocked cosmetic IDs.
    pub fn claim_all_available(&mut self) -> (RewardBundle, Vec<String>) {
        let mut total = RewardBundle::default();
        let mut cosmetics = Vec::new();
        let track = default_mastery_track();

        for tier in &track {
            if tier.level > self.level {
                break;
            }
            if !self.claimed_free_levels.contains(&tier.level) {
                self.claimed_free_levels.insert(tier.level);
                accumulate_reward(
                    &tier.free_reward,
                    &mut total,
                    &mut cosmetics,
                    &mut self.unlocked_cosmetics,
                );
            }
            if self.astral_pass_unlocked && !self.claimed_astral_levels.contains(&tier.level) {
                self.claimed_astral_levels.insert(tier.level);
                accumulate_reward(
                    &tier.astral_reward,
                    &mut total,
                    &mut cosmetics,
                    &mut self.unlocked_cosmetics,
                );
            }
        }

        (total, cosmetics)
    }
}

fn accumulate_reward(
    reward: &MasteryReward,
    total: &mut RewardBundle,
    cosmetics: &mut Vec<String>,
    unlocked: &mut BTreeSet<String>,
) {
    total.stellar_jades = total
        .stellar_jades
        .saturating_add(reward.bundle.stellar_jades);
    total.mastery_xp = total.mastery_xp.saturating_add(reward.bundle.mastery_xp);
    total.cosmetic_tokens = total
        .cosmetic_tokens
        .saturating_add(reward.bundle.cosmetic_tokens);
    if let Some(ref id) = reward.cosmetic_unlock_id
        && unlocked.insert(id.clone())
    {
        cosmetics.push(id.clone());
    }
}

/// Builds the canonical 50-level Trailblaze Mastery track definition.
#[must_use]
pub fn default_mastery_track() -> Vec<MasteryTier> {
    (1..=MAX_MASTERY_LEVEL)
        .map(|level| {
            let (free_cosmetic, free_slot) = free_lane_cosmetic(level);
            let (astral_cosmetic, astral_slot) = astral_lane_cosmetic(level);

            let free_jades = if level % 5 == 0 { 150 } else { 50 };
            let free_tokens = u32::from(level % 10 == 0);
            let astral_jades = if level % 5 == 0 { 300 } else { 100 };
            let astral_tokens = u32::from(level % 5 == 0);

            MasteryTier {
                level,
                free_reward: MasteryReward {
                    bundle: RewardBundle::new(free_jades, 0, free_tokens),
                    cosmetic_unlock_id: free_cosmetic.map(str::to_owned),
                    cosmetic_slot: free_slot,
                },
                astral_reward: MasteryReward {
                    bundle: RewardBundle::new(astral_jades, 0, astral_tokens),
                    cosmetic_unlock_id: astral_cosmetic.map(str::to_owned),
                    cosmetic_slot: astral_slot,
                },
            }
        })
        .collect()
}

fn free_lane_cosmetic(level: u8) -> (Option<&'static str>, Option<CosmeticSlot>) {
    match level {
        5 => (Some("title:express_passenger"), Some(CosmeticSlot::Title)),
        15 => (Some("avatar:march_snapshot"), Some(CosmeticSlot::Avatar)),
        25 => (Some("sleeve:belobog_frost"), Some(CosmeticSlot::Sleeve)),
        40 => (Some("playmat:astral_carriage"), Some(CosmeticSlot::Playmat)),
        50 => (Some("title:trailblaze_luminary"), Some(CosmeticSlot::Title)),
        _ => (None, None),
    }
}

fn astral_lane_cosmetic(level: u8) -> (Option<&'static str>, Option<CosmeticSlot>) {
    match level {
        1 => (Some("sleeve:express_starlight"), Some(CosmeticSlot::Sleeve)),
        10 => (Some("avatar:stelle_bat"), Some(CosmeticSlot::Avatar)),
        20 => (
            Some("playmat:herta_observatory"),
            Some(CosmeticSlot::Playmat),
        ),
        30 => (Some("sleeve:luofu_ambrosia"), Some(CosmeticSlot::Sleeve)),
        35 => (Some("avatar:dan_heng_jade"), Some(CosmeticSlot::Avatar)),
        45 => (
            Some("playmat:penacony_golden_hour"),
            Some(CosmeticSlot::Playmat),
        ),
        50 => (Some("title:aeon_witness"), Some(CosmeticSlot::Title)),
        _ => (None, None),
    }
}
