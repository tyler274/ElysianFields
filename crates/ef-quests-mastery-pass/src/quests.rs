//! Deterministic daily and weekly quest catalog, rotation, reroll, and claiming.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{ProgressionEvent, QuestsMasteryError, RewardBundle, fnv1a_64_update};

/// Number of active daily quest slots maintained after rotation.
pub const DAILY_QUEST_SLOTS: usize = 3;

/// Number of active weekly quest slots maintained after rotation.
pub const WEEKLY_QUEST_SLOTS: usize = 3;

/// Daily reroll allowance granted on each fresh day rotation.
pub const DEFAULT_DAILY_REROLLS: u8 = 1;

/// Cadence governing quest rotation and reroll eligibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestCadence {
    /// Rotates every day index; eligible for 1 reroll/day.
    Daily,
    /// Rotates every week index (`day_index / 7`).
    Weekly,
}

/// Magic color identity filter used by color-specific spell quests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorIdentity {
    /// White.
    White,
    /// Blue.
    Blue,
    /// Black.
    Black,
    /// Red.
    Red,
    /// Green.
    Green,
    /// Colorless.
    Colorless,
}

/// Objective family tracked by a quest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuestKind {
    /// Play a target number of lands.
    PlayLands,
    /// Cast a commander from the command zone.
    CastCommanders,
    /// Win Commander pods (`require_win = true`) or complete any pod (`false`).
    CommanderPod {
        /// Whether victory is required for credit.
        require_win: bool,
    },
    /// Cast spells matching a specific color identity.
    CastSpellsOfColor {
        /// Required color identity.
        color: ColorIdentity,
    },
    /// Deal combat damage to opponents.
    TriggerCombatDamage,
    /// Complete Divergent Roguelike stages.
    CompleteRoguelikeStages,
    /// Play HSR Story campaign chapters.
    PlayStoryChapters,
    /// Complete Draft or Sealed limited events.
    CompleteLimitedEvents,
}

impl QuestKind {
    /// Computes how much progress `event` contributes toward this objective.
    #[must_use]
    pub fn match_event(&self, event: &ProgressionEvent) -> u32 {
        match (self, event) {
            (Self::PlayLands, ProgressionEvent::PlayLands { count }) => *count,
            (Self::CastCommanders, ProgressionEvent::CastCommander { count }) => *count,
            (
                Self::CommanderPod { require_win },
                ProgressionEvent::CompleteCommanderPod { won },
            ) => {
                if !*require_win || *won {
                    1
                } else {
                    0
                }
            }
            (
                Self::CastSpellsOfColor { color: expected },
                ProgressionEvent::CastSpellsOfColor { color, count },
            ) => {
                if expected == color {
                    *count
                } else {
                    0
                }
            }
            (Self::TriggerCombatDamage, ProgressionEvent::CombatDamage { amount }) => *amount,
            (Self::CompleteRoguelikeStages, ProgressionEvent::CompleteRoguelikeStage { count }) => {
                *count
            }
            (Self::PlayStoryChapters, ProgressionEvent::PlayStoryChapter { count }) => *count,
            (Self::CompleteLimitedEvents, ProgressionEvent::CompleteLimitedEvent { count }) => {
                *count
            }
            _ => 0,
        }
    }
}

/// Static template used to instantiate rotating daily or weekly quests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestTemplate {
    /// Stable unique identifier.
    pub id: String,
    /// Player-facing title.
    pub title: String,
    /// Daily or weekly cadence.
    pub cadence: QuestCadence,
    /// Objective matching rule.
    pub kind: QuestKind,
    /// Progress threshold required for completion.
    pub target: u32,
    /// Reward granted once when claimed.
    pub reward: RewardBundle,
}

/// Active quest instance tracked on a player profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveQuest {
    /// Template identifier backing this slot.
    pub id: String,
    /// Player-facing title.
    pub title: String,
    /// Daily or weekly cadence.
    pub cadence: QuestCadence,
    /// Objective matching rule.
    pub kind: QuestKind,
    /// Clamped progress in `0..=target`.
    pub progress: u32,
    /// Required target (`>= 1`).
    pub target: u32,
    /// Reward bundle granted once upon claim.
    pub reward: RewardBundle,
    /// Whether the reward has already been claimed.
    pub claimed: bool,
    /// Period index (`day_index` for daily, `week_index` for weekly) when assigned.
    pub assigned_period: u64,
}

impl ActiveQuest {
    /// Instantiates a fresh quest from a template for `assigned_period`.
    #[must_use]
    pub fn from_template(template: &QuestTemplate, assigned_period: u64) -> Self {
        Self {
            id: template.id.clone(),
            title: template.title.clone(),
            cadence: template.cadence,
            kind: template.kind.clone(),
            progress: 0,
            target: template.target,
            reward: template.reward.clone(),
            claimed: false,
            assigned_period,
        }
    }

    /// Returns `true` when `target > 0` and progress has reached the completion threshold.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.target > 0 && self.progress >= self.target
    }

    /// Applies positive progress clamped to `0..=self.target`.
    /// Returns the effective amount added (0 if already complete or claimed).
    pub fn add_progress(&mut self, delta: u32) -> u32 {
        if self.claimed || self.progress >= self.target || delta == 0 {
            return 0;
        }
        let next = self.progress.saturating_add(delta).min(self.target);
        let applied = next.saturating_sub(self.progress);
        self.progress = next;
        applied
    }
}

/// Complete quest log state stored inside [`crate::ProgressionStore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestState {
    /// Seed mixed into deterministic rotation and reroll selection.
    pub rotation_seed: u64,
    /// Current day index last rotated into.
    pub current_day: u64,
    /// Current week index (`day / 7`) last rotated into.
    pub current_week: u64,
    /// Remaining daily rerolls for `current_day`.
    pub rerolls_remaining: u8,
    /// Active daily quests.
    pub dailies: Vec<ActiveQuest>,
    /// Active weekly quests.
    pub weeklies: Vec<ActiveQuest>,
    /// History of claimed quest instances (`period:quest_id`) for claim-once auditability.
    pub claimed_history: BTreeSet<String>,
}

impl QuestState {
    /// Initializes quest state with deterministic day 0 / week 0 rotations.
    #[must_use]
    pub fn new(rotation_seed: u64, day_index: u64) -> Self {
        let week_index = day_index / 7;
        let daily_pool = default_daily_quest_templates();
        let weekly_pool = default_weekly_quest_templates();
        let dailies = select_templates(
            &daily_pool,
            DAILY_QUEST_SLOTS,
            rotation_seed,
            day_index,
            0x0044_4149_4c59,
        )
        .into_iter()
        .map(|tpl| ActiveQuest::from_template(tpl, day_index))
        .collect();
        let weeklies = select_templates(
            &weekly_pool,
            WEEKLY_QUEST_SLOTS,
            rotation_seed,
            week_index,
            0x0057_4545_4b4c,
        )
        .into_iter()
        .map(|tpl| ActiveQuest::from_template(tpl, week_index))
        .collect();

        Self {
            rotation_seed,
            current_day: day_index,
            current_week: week_index,
            rerolls_remaining: DEFAULT_DAILY_REROLLS,
            dailies,
            weeklies,
            claimed_history: BTreeSet::new(),
        }
    }

    /// Deterministically rotates daily quests when `day_index > self.current_day`
    /// and weekly quests when `day_index / 7 > self.current_week`.
    ///
    /// Returns `(daily_rotated, weekly_rotated)`.
    pub fn rotate_to_day(&mut self, day_index: u64) -> (bool, bool) {
        let mut daily_rotated = false;
        let mut weekly_rotated = false;

        if day_index > self.current_day {
            self.current_day = day_index;
            self.rerolls_remaining = DEFAULT_DAILY_REROLLS;
            let pool = default_daily_quest_templates();
            self.dailies = select_templates(
                &pool,
                DAILY_QUEST_SLOTS,
                self.rotation_seed,
                day_index,
                0x0044_4149_4c59,
            )
            .into_iter()
            .map(|tpl| ActiveQuest::from_template(tpl, day_index))
            .collect();
            daily_rotated = true;
        }

        let week_index = day_index / 7;
        if week_index > self.current_week {
            self.current_week = week_index;
            let pool = default_weekly_quest_templates();
            self.weeklies = select_templates(
                &pool,
                WEEKLY_QUEST_SLOTS,
                self.rotation_seed,
                week_index,
                0x0057_4545_4b4c,
            )
            .into_iter()
            .map(|tpl| ActiveQuest::from_template(tpl, week_index))
            .collect();
            weekly_rotated = true;
        }

        (daily_rotated, weekly_rotated)
    }

    /// Applies a gameplay event across all active daily and weekly quests.
    /// Returns total effective progress points applied across all matching quests.
    pub fn record_event(&mut self, event: &ProgressionEvent) -> u32 {
        let mut total = 0u32;
        for quest in self.dailies.iter_mut().chain(self.weeklies.iter_mut()) {
            let delta = quest.kind.match_event(event);
            if delta > 0 {
                total = total.saturating_add(quest.add_progress(delta));
            }
        }
        total
    }

    /// Directly adds clamped progress to a specific active quest by identifier.
    pub fn add_quest_progress(
        &mut self,
        quest_id: &str,
        delta: u32,
    ) -> Result<u32, QuestsMasteryError> {
        if delta == 0 {
            return Err(QuestsMasteryError::ZeroAmount {
                context: format!("quest:{quest_id}"),
            });
        }
        let quest = self
            .find_mut(quest_id)
            .ok_or_else(|| QuestsMasteryError::QuestNotFound {
                quest_id: quest_id.to_owned(),
            })?;
        Ok(quest.add_progress(delta))
    }

    /// Claims a completed quest reward exactly once.
    pub fn claim(&mut self, quest_id: &str) -> Result<RewardBundle, QuestsMasteryError> {
        let period_key = {
            let quest = self
                .find(quest_id)
                .ok_or_else(|| QuestsMasteryError::QuestNotFound {
                    quest_id: quest_id.to_owned(),
                })?;
            if quest.claimed {
                return Err(QuestsMasteryError::QuestAlreadyClaimed {
                    quest_id: quest_id.to_owned(),
                });
            }
            if !quest.is_complete() {
                return Err(QuestsMasteryError::QuestIncomplete {
                    quest_id: quest_id.to_owned(),
                    progress: quest.progress,
                    target: quest.target,
                });
            }
            format!("{:?}:{}:{}", quest.cadence, quest.assigned_period, quest.id)
        };
        if self.claimed_history.contains(&period_key) {
            return Err(QuestsMasteryError::QuestAlreadyClaimed {
                quest_id: quest_id.to_owned(),
            });
        }
        let quest = self
            .find_mut(quest_id)
            .ok_or_else(|| QuestsMasteryError::QuestNotFound {
                quest_id: quest_id.to_owned(),
            })?;
        quest.claimed = true;
        let reward = quest.reward.clone();
        self.claimed_history.insert(period_key);
        Ok(reward)
    }

    /// Rerolls one uncompleted, unclaimed daily quest using the single daily reroll token.
    pub fn reroll_daily(&mut self, quest_id: &str) -> Result<ActiveQuest, QuestsMasteryError> {
        if self.weeklies.iter().any(|q| q.id == quest_id) {
            return Err(QuestsMasteryError::CannotRerollWeekly {
                quest_id: quest_id.to_owned(),
            });
        }
        if self.rerolls_remaining == 0 {
            return Err(QuestsMasteryError::NoRerollsRemaining {
                day_index: self.current_day,
            });
        }
        let idx = self
            .dailies
            .iter()
            .position(|q| q.id == quest_id)
            .ok_or_else(|| QuestsMasteryError::QuestNotFound {
                quest_id: quest_id.to_owned(),
            })?;
        if self.dailies[idx].claimed || self.dailies[idx].is_complete() {
            return Err(QuestsMasteryError::QuestNotRerollable {
                quest_id: quest_id.to_owned(),
            });
        }

        let active_ids: BTreeSet<&str> = self.dailies.iter().map(|q| q.id.as_str()).collect();
        let pool = default_daily_quest_templates();
        let candidates: Vec<&QuestTemplate> = pool
            .iter()
            .filter(|tpl| !active_ids.contains(tpl.id.as_str()))
            .collect();
        if candidates.is_empty() {
            return Err(QuestsMasteryError::NoReplacementQuest {
                quest_id: quest_id.to_owned(),
            });
        }

        let pick_idx = deterministic_index(
            self.rotation_seed,
            self.current_day,
            0x5245_524f_4c4c,
            quest_id.as_bytes(),
            candidates.len(),
        );
        let replacement = ActiveQuest::from_template(candidates[pick_idx], self.current_day);
        self.dailies[idx] = replacement.clone();
        self.rerolls_remaining -= 1;
        Ok(replacement)
    }

    /// Finds an active quest by identifier.
    #[must_use]
    pub fn find(&self, quest_id: &str) -> Option<&ActiveQuest> {
        self.dailies
            .iter()
            .chain(self.weeklies.iter())
            .find(|q| q.id == quest_id)
    }

    fn find_mut(&mut self, quest_id: &str) -> Option<&mut ActiveQuest> {
        self.dailies
            .iter_mut()
            .chain(self.weeklies.iter_mut())
            .find(|q| q.id == quest_id)
    }
}

fn deterministic_index(seed: u64, period: u64, salt: u64, extra: &[u8], len: usize) -> usize {
    let mut hash = ef_core::digest::FNV1A_OFFSET_BASIS_64;
    hash = fnv1a_64_update(hash, &seed.to_le_bytes());
    hash = fnv1a_64_update(hash, &period.to_le_bytes());
    hash = fnv1a_64_update(hash, &salt.to_le_bytes());
    hash = fnv1a_64_update(hash, extra);
    (hash as usize) % len
}

fn select_templates<'a>(
    pool: &'a [QuestTemplate],
    count: usize,
    seed: u64,
    period: u64,
    salt: u64,
) -> Vec<&'a QuestTemplate> {
    let mut available: Vec<&'a QuestTemplate> = pool.iter().collect();
    let mut chosen = Vec::with_capacity(count.min(available.len()));
    let target = count.min(available.len());
    for slot in 0..target {
        let idx = deterministic_index(
            seed,
            period,
            salt,
            &(slot as u64).to_le_bytes(),
            available.len(),
        );
        chosen.push(available.remove(idx));
    }
    chosen
}

/// Default pool of daily quest templates covering lands, commanders, pods,
/// color-identity spells, combat damage, roguelike stages, story, and limited.
#[must_use]
pub fn default_daily_quest_templates() -> Vec<QuestTemplate> {
    vec![
        QuestTemplate {
            id: "daily_play_lands".to_owned(),
            title: "Chart the Star-Rails".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::PlayLands,
            target: 20,
            reward: RewardBundle::new(150, 250, 0),
        },
        QuestTemplate {
            id: "daily_cast_commanders".to_owned(),
            title: "Call the Vanguard".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::CastCommanders,
            target: 3,
            reward: RewardBundle::new(200, 300, 0),
        },
        QuestTemplate {
            id: "daily_complete_commander_pod".to_owned(),
            title: "Four-Seat Diplomacy".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::CommanderPod { require_win: false },
            target: 2,
            reward: RewardBundle::new(250, 350, 0),
        },
        QuestTemplate {
            id: "daily_cast_blue_spells".to_owned(),
            title: "Echoes of the Genius Society".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::CastSpellsOfColor {
                color: ColorIdentity::Blue,
            },
            target: 15,
            reward: RewardBundle::new(150, 250, 0),
        },
        QuestTemplate {
            id: "daily_cast_red_spells".to_owned(),
            title: "Trailblaze Ignition".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::CastSpellsOfColor {
                color: ColorIdentity::Red,
            },
            target: 15,
            reward: RewardBundle::new(150, 250, 0),
        },
        QuestTemplate {
            id: "daily_combat_damage".to_owned(),
            title: "Break the Line".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::TriggerCombatDamage,
            target: 40,
            reward: RewardBundle::new(200, 300, 0),
        },
        QuestTemplate {
            id: "daily_roguelike_stage".to_owned(),
            title: "Divergent Run".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::CompleteRoguelikeStages,
            target: 2,
            reward: RewardBundle::new(200, 350, 0),
        },
        QuestTemplate {
            id: "daily_story_chapter".to_owned(),
            title: "Logbook Entry".to_owned(),
            cadence: QuestCadence::Daily,
            kind: QuestKind::PlayStoryChapters,
            target: 1,
            reward: RewardBundle::new(150, 250, 0),
        },
    ]
}

/// Default pool of weekly quest templates spanning long-horizon objectives.
#[must_use]
pub fn default_weekly_quest_templates() -> Vec<QuestTemplate> {
    vec![
        QuestTemplate {
            id: "weekly_win_commander_pods".to_owned(),
            title: "Sovereign of the Table".to_owned(),
            cadence: QuestCadence::Weekly,
            kind: QuestKind::CommanderPod { require_win: true },
            target: 3,
            reward: RewardBundle::new(600, 1_200, 1),
        },
        QuestTemplate {
            id: "weekly_play_lands".to_owned(),
            title: "Survey the Cosmos".to_owned(),
            cadence: QuestCadence::Weekly,
            kind: QuestKind::PlayLands,
            target: 100,
            reward: RewardBundle::new(500, 1_000, 0),
        },
        QuestTemplate {
            id: "weekly_cast_black_spells".to_owned(),
            title: "Pact of the Stellaron".to_owned(),
            cadence: QuestCadence::Weekly,
            kind: QuestKind::CastSpellsOfColor {
                color: ColorIdentity::Black,
            },
            target: 50,
            reward: RewardBundle::new(500, 1_000, 0),
        },
        QuestTemplate {
            id: "weekly_combat_damage".to_owned(),
            title: "Stellar Bombardment".to_owned(),
            cadence: QuestCadence::Weekly,
            kind: QuestKind::TriggerCombatDamage,
            target: 200,
            reward: RewardBundle::new(550, 1_100, 0),
        },
        QuestTemplate {
            id: "weekly_roguelike_stages".to_owned(),
            title: "Equation Hunter".to_owned(),
            cadence: QuestCadence::Weekly,
            kind: QuestKind::CompleteRoguelikeStages,
            target: 10,
            reward: RewardBundle::new(650, 1_250, 1),
        },
        QuestTemplate {
            id: "weekly_story_chapters".to_owned(),
            title: "Chronicle Keeper".to_owned(),
            cadence: QuestCadence::Weekly,
            kind: QuestKind::PlayStoryChapters,
            target: 5,
            reward: RewardBundle::new(500, 1_000, 0),
        },
        QuestTemplate {
            id: "weekly_limited_events".to_owned(),
            title: "Architect of Drafts".to_owned(),
            cadence: QuestCadence::Weekly,
            kind: QuestKind::CompleteLimitedEvents,
            target: 2,
            reward: RewardBundle::new(700, 1_400, 1),
        },
    ]
}
