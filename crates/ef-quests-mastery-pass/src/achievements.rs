//! Achievements catalog (18 milestones across 6 modes) with unlock
//! deduplication and timestamp/match provenance.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{QuestsMasteryError, RewardBundle};

/// Category grouping for progression achievements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AchievementCategory {
    /// Four-player Commander pod milestones.
    Commander,
    /// HSR Story campaign milestones.
    Story,
    /// Divergent Roguelike milestones.
    Roguelike,
    /// PvPvE Betrayal / Raccoon mode milestones.
    PvPvEBetrayal,
    /// Draft and Sealed limited milestones.
    Draft,
    /// Deck and collection milestones.
    Collection,
}

/// Static milestone definition in the achievements catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementDefinition {
    /// Unique identifier.
    pub id: String,
    /// Player-facing title.
    pub title: String,
    /// Description of the milestone requirement.
    pub description: String,
    /// Category grouping.
    pub category: AchievementCategory,
    /// Reward granted once when unlocked.
    pub reward: RewardBundle,
}

/// Persisted unlock record with provenance metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementUnlock {
    /// Unlocked achievement identifier.
    pub achievement_id: String,
    /// Deterministic caller-supplied UNIX timestamp (seconds).
    pub unlocked_at_unix: u64,
    /// Match, run, or event identifier proving where the unlock occurred.
    pub match_id: String,
}

/// Tracked achievement unlock ledger stored inside [`crate::ProgressionStore`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementState {
    /// Unlocked achievements keyed by `achievement_id` for O(log n) deduplication.
    pub unlocked: BTreeMap<String, AchievementUnlock>,
}

impl AchievementState {
    /// Initializes an empty unlock ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            unlocked: BTreeMap::new(),
        }
    }

    /// Unlocks an achievement once, storing timestamp and match provenance.
    pub fn unlock(
        &mut self,
        achievement_id: &str,
        unlocked_at_unix: u64,
        match_id: &str,
    ) -> Result<RewardBundle, QuestsMasteryError> {
        let trimmed_match = match_id.trim();
        if trimmed_match.is_empty() {
            return Err(QuestsMasteryError::EmptyMatchProvenance {
                achievement_id: achievement_id.to_owned(),
            });
        }
        let catalog = default_achievement_catalog();
        let def = catalog
            .into_iter()
            .find(|a| a.id == achievement_id)
            .ok_or_else(|| QuestsMasteryError::AchievementNotFound {
                achievement_id: achievement_id.to_owned(),
            })?;
        if self.unlocked.contains_key(achievement_id) {
            return Err(QuestsMasteryError::AchievementAlreadyUnlocked {
                achievement_id: achievement_id.to_owned(),
            });
        }

        self.unlocked.insert(
            achievement_id.to_owned(),
            AchievementUnlock {
                achievement_id: achievement_id.to_owned(),
                unlocked_at_unix,
                match_id: trimmed_match.to_owned(),
            },
        );
        Ok(def.reward)
    }

    /// Returns `true` if `achievement_id` has been unlocked.
    #[must_use]
    pub fn is_unlocked(&self, achievement_id: &str) -> bool {
        self.unlocked.contains_key(achievement_id)
    }

    /// Returns the recorded unlock provenance, if present.
    #[must_use]
    pub fn provenance(&self, achievement_id: &str) -> Option<&AchievementUnlock> {
        self.unlocked.get(achievement_id)
    }
}

/// Returns the canonical catalog of 18 achievements (3 per category).
#[must_use]
pub fn default_achievement_catalog() -> Vec<AchievementDefinition> {
    vec![
        // Commander (3)
        AchievementDefinition {
            id: "ach_cmd_first_victory".to_owned(),
            title: "First Command".to_owned(),
            description: "Win your first four-player Commander pod.".to_owned(),
            category: AchievementCategory::Commander,
            reward: RewardBundle::new(200, 400, 0),
        },
        AchievementDefinition {
            id: "ach_cmd_commander_damage_ko".to_owned(),
            title: "Lethal Trajectory".to_owned(),
            description: "Eliminate an opponent with 21 commander damage.".to_owned(),
            category: AchievementCategory::Commander,
            reward: RewardBundle::new(300, 600, 1),
        },
        AchievementDefinition {
            id: "ach_cmd_ten_pods".to_owned(),
            title: "Veteran Diplomat".to_owned(),
            description: "Complete 10 Commander pods without conceding early.".to_owned(),
            category: AchievementCategory::Commander,
            reward: RewardBundle::new(400, 800, 1),
        },
        // Story (3)
        AchievementDefinition {
            id: "ach_story_herta_clear".to_owned(),
            title: "Station Secured".to_owned(),
            description: "Complete the Herta Space Station story arc.".to_owned(),
            category: AchievementCategory::Story,
            reward: RewardBundle::new(200, 500, 0),
        },
        AchievementDefinition {
            id: "ach_story_belobog_clear".to_owned(),
            title: "Thaw of Jarilo-VI".to_owned(),
            description: "Complete the Belobog campaign arc.".to_owned(),
            category: AchievementCategory::Story,
            reward: RewardBundle::new(300, 600, 1),
        },
        AchievementDefinition {
            id: "ach_story_penacony_clear".to_owned(),
            title: "Waking from the Dream".to_owned(),
            description: "Complete the Penacony campaign arc.".to_owned(),
            category: AchievementCategory::Story,
            reward: RewardBundle::new(450, 900, 1),
        },
        // Roguelike (3)
        AchievementDefinition {
            id: "ach_rogue_first_clear".to_owned(),
            title: "Equation Solved".to_owned(),
            description: "Complete a full Divergent Roguelike run.".to_owned(),
            category: AchievementCategory::Roguelike,
            reward: RewardBundle::new(250, 500, 0),
        },
        AchievementDefinition {
            id: "ach_rogue_curio_hoard".to_owned(),
            title: "Vault of Curios".to_owned(),
            description: "Carry 8 or more curios into a final boss stage.".to_owned(),
            category: AchievementCategory::Roguelike,
            reward: RewardBundle::new(300, 600, 1),
        },
        AchievementDefinition {
            id: "ach_rogue_zero_loss_boss".to_owned(),
            title: "Flawless Divergence".to_owned(),
            description: "Defeat a Divergent boss stage without losing life.".to_owned(),
            category: AchievementCategory::Roguelike,
            reward: RewardBundle::new(450, 900, 1),
        },
        // PvPvE Betrayal (3)
        AchievementDefinition {
            id: "ach_betray_clean_flip".to_owned(),
            title: "Knife Behind the Curtain".to_owned(),
            description: "Win a PvPvE Betrayal match after flipping allegiance.".to_owned(),
            category: AchievementCategory::PvPvEBetrayal,
            reward: RewardBundle::new(250, 500, 0),
        },
        AchievementDefinition {
            id: "ach_betray_expose_traitor".to_owned(),
            title: "Counter-Intelligence".to_owned(),
            description: "Defeat the hidden traitor before the final round.".to_owned(),
            category: AchievementCategory::PvPvEBetrayal,
            reward: RewardBundle::new(350, 700, 1),
        },
        AchievementDefinition {
            id: "ach_betray_raccoon_heist".to_owned(),
            title: "Trashcan Sovereign".to_owned(),
            description: "Escape with the full loot pool in Raccoon mode.".to_owned(),
            category: AchievementCategory::PvPvEBetrayal,
            reward: RewardBundle::new(400, 800, 1),
        },
        // Draft (3)
        AchievementDefinition {
            id: "ach_draft_trophy".to_owned(),
            title: "Limited Champion".to_owned(),
            description: "Go undefeated in a Draft event.".to_owned(),
            category: AchievementCategory::Draft,
            reward: RewardBundle::new(350, 700, 1),
        },
        AchievementDefinition {
            id: "ach_draft_sealed_pool".to_owned(),
            title: "Sealed Specialist".to_owned(),
            description: "Finish a Sealed event with at least 4 match wins.".to_owned(),
            category: AchievementCategory::Draft,
            reward: RewardBundle::new(250, 500, 0),
        },
        AchievementDefinition {
            id: "ach_draft_five_color".to_owned(),
            title: "Prismatic Architect".to_owned(),
            description: "Win a Draft match with a five-color deck.".to_owned(),
            category: AchievementCategory::Draft,
            reward: RewardBundle::new(400, 800, 1),
        },
        // Collection (3)
        AchievementDefinition {
            id: "ach_col_first_sleeve".to_owned(),
            title: "Dressed for Orbit".to_owned(),
            description: "Unlock your first card sleeve cosmetic.".to_owned(),
            category: AchievementCategory::Collection,
            reward: RewardBundle::new(150, 300, 0),
        },
        AchievementDefinition {
            id: "ach_col_ten_cosmetics".to_owned(),
            title: "Curator of Wonders".to_owned(),
            description: "Unlock 10 cosmetics across sleeves, playmats, avatars, or titles."
                .to_owned(),
            category: AchievementCategory::Collection,
            reward: RewardBundle::new(300, 600, 1),
        },
        AchievementDefinition {
            id: "ach_col_mastery_fifty".to_owned(),
            title: "End of the Track".to_owned(),
            description: "Reach level 50 on the Trailblaze Mastery track.".to_owned(),
            category: AchievementCategory::Collection,
            reward: RewardBundle::new(500, 0, 2),
        },
    ]
}
