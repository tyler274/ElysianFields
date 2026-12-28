//! Lapidary Extraction quests, Commander Draft/Sealed/4p milestones, weather/thunder
//! spectacle achievements, and strictly cosmetic permanent Intaglio mastery tracks.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, and strictly ASCII.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fnv1a_64;

/// Maximum level on the permanent Intaglio Mastery track (`1..=20`).
pub const MAX_INTAGLIO_MASTERY_LEVEL: u8 = 20;

/// Mastery XP required per Intaglio Mastery level.
pub const INTAGLIO_XP_PER_LEVEL: u64 = 500;

/// Cadence for Lapidary Extraction quests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapidaryQuestCadence {
    /// Refreshes on each daily rotation index.
    Daily,
    /// Refreshes on each weekly rotation index.
    Weekly,
}

/// Goal type for daily and weekly Lapidary Extraction quests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapidaryQuestKind {
    /// Extract secured mineral lots from a raid into the vault.
    ExtractSecuredLots,
    /// Facet gemstones at the lapidary bench.
    FacetGemstones,
    /// Forge a Reverse Pavilion or Essex Crystal carving.
    ForgeIntaglioCarving,
    /// Complete an extraction run keeping the soulbound starter floor intact.
    ProtectStarterFloor,
    /// Survive a heavy storm encounter with active lightning cues.
    SurviveStormRun,
}

/// One active Lapidary Extraction quest entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryQuest {
    /// Stable quest identifier.
    pub quest_id: String,
    /// Daily or weekly cadence.
    pub cadence: LapidaryQuestCadence,
    /// Tracked objective kind.
    pub kind: LapidaryQuestKind,
    /// Short player-facing ASCII title.
    pub title: String,
    /// Current progress counter.
    pub progress: u32,
    /// Completion target (`>= 1`).
    pub target: u32,
    /// Intaglio Mastery XP granted when claimed.
    pub xp_reward: u32,
    /// Cosmetic tokens granted when claimed.
    pub cosmetic_tokens: u32,
    /// Whether the reward has already been claimed.
    pub claimed: bool,
}

impl LapidaryQuest {
    /// Returns `true` once `target > 0` and `progress >= target`.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.target > 0 && self.progress >= self.target
    }
}

/// Goal type for Commander Draft, Sealed, Cube, and 4-player pod milestones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftMilestoneKind {
    /// Complete a 20-card / 2-pick Commander Draft.
    CommanderDraft20Card,
    /// Complete a 6-pack Commander Sealed event.
    CommanderSealed6Pack,
    /// Draft an HSR Planar Cube pod.
    HsrPlanarCubeDraft,
    /// Win a 4-player Commander pod.
    WinFourPlayerPod,
    /// Cast both Partner commanders in the same match.
    CastBothPartners,
}

/// One cumulative Draft/Sealed/4p milestone entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftMilestone {
    /// Stable milestone identifier.
    pub milestone_id: String,
    /// Objective kind.
    pub kind: DraftMilestoneKind,
    /// Short ASCII title.
    pub title: String,
    /// Current progress count.
    pub progress: u32,
    /// Completion target (`>= 1`).
    pub target: u32,
    /// Intaglio Mastery XP granted upon completion.
    pub xp_reward: u32,
    /// Optional permanent learned design ID unlocked upon completion.
    pub unlock_design_id: Option<String>,
    /// True once milestone completion has been awarded.
    pub unlocked: bool,
}

/// Kind of weather or thunder spectacle achievement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpectacleAchievementKind {
    /// Land a lethal Commander hit triggering the lightning-flash + `343 m/s` thunder cue.
    LethalThunderFinisher,
    /// Finish a match during severe rainfall intensity (`>= 7_500` BPS).
    SevereRainVictory,
    /// Trigger an Essex Crystal Masterwork finisher cue.
    EssexCrystalFinisher,
    /// Complete a full kinetic combat sequence with `ReducedMotion` enabled.
    AccessibleSpectacleComplete,
}

/// One weather/thunder spectacle achievement record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectacleAchievement {
    /// Stable achievement identifier.
    pub achievement_id: String,
    /// Spectacle kind.
    pub kind: SpectacleAchievementKind,
    /// Short ASCII title.
    pub title: String,
    /// Intaglio Mastery XP granted when first unlocked.
    pub xp_reward: u32,
    /// Cosmetic title slug granted on unlock.
    pub cosmetic_title: String,
    /// True once unlocked (anti-duplicate invariant).
    pub unlocked: bool,
}

/// Cosmetic-only reward category unlocked on the Intaglio Mastery track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioRewardKind {
    /// Card sleeve cosmetic skin.
    CosmeticSleeve,
    /// Playmat surface cosmetic skin.
    CosmeticPlaymat,
    /// Profile title cosmetic badge.
    CosmeticTitle,
    /// Holographic foil shader tint preset.
    CosmeticFoilPreset,
    /// Permanent append-only lapidary carving design schematic.
    PermanentCarvingDesign,
}

impl IntaglioRewardKind {
    /// Total mapping from `u8` (used in tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 5 {
            0 => Self::CosmeticSleeve,
            1 => Self::CosmeticPlaymat,
            2 => Self::CosmeticTitle,
            3 => Self::CosmeticFoilPreset,
            _ => Self::PermanentCarvingDesign,
        }
    }
}

/// One tier along the permanent cosmetic/intaglio mastery track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntaglioMasteryTier {
    /// Level index (`1..=MAX_INTAGLIO_MASTERY_LEVEL`).
    pub level: u8,
    /// Short ASCII display name for this tier reward.
    pub reward_label: String,
    /// Strictly cosmetic or permanent-design reward classification.
    pub reward_kind: IntaglioRewardKind,
    /// Optional permanent learned-design ID unlocked at this tier.
    pub learned_design_id: Option<String>,
    /// True if unlocked via optional paid cosmetic lane (still zero competitive power!).
    pub requires_cosmetic_pass: bool,
    /// Always `0`: mastery tiers never grant competitive balance advantages.
    pub competitive_power_bonus_bps: u16,
    /// Always `false`: mastery tiers never gate soulbound starter decks.
    pub gates_starter_deck: bool,
    /// Whether this reward has been claimed.
    pub claimed: bool,
}

/// Permanent append-only learned design reward surviving raid wipes and ante losses.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LearnedDesignReward {
    /// Stable learned design slug identifier.
    pub design_id: String,
    /// Always `true`: learned designs are strictly permanent.
    pub is_permanent: bool,
}

impl LearnedDesignReward {
    /// Constructs a strictly permanent learned design record.
    #[must_use]
    pub fn permanent(design_id: impl Into<String>) -> Self {
        Self {
            design_id: design_id.into(),
            is_permanent: true,
        }
    }
}

/// Events routed into [`LapidaryDraftProgressionState::apply_event`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum LapidaryTrackEvent {
    /// Extracted secured mineral lots into vault storage.
    ExtractedSecuredLots { count: u32 },
    /// Faceted gemstones at the lapidary bench.
    FacetedGemstones { count: u32 },
    /// Forged an intaglio carving (front, reverse, or Essex).
    ForgedIntaglioCarving { count: u32 },
    /// Finished an extraction run with starter deck floor intact.
    CompletedRunWithStarterFloor,
    /// Survived a severe storm encounter.
    SurvivedStormRun,
    /// Completed a 20-card / 2-pick Commander Draft.
    CompletedCommanderDraft,
    /// Completed a 6-pack Commander Sealed event.
    CompletedCommanderSealed,
    /// Drafted an HSR Planar Cube.
    CompletedHsrPlanarCube,
    /// Won a 4-player Commander pod.
    WonFourPlayerPod,
    /// Cast both Partner commanders in one match.
    CastBothPartners,
    /// Triggered a lethal Commander lightning + `343 m/s` thunder cue.
    TriggeredLethalThunderFinisher,
    /// Won a match under severe rainfall (`rain_intensity_bps >= 7_500`).
    WonInSevereRain { rain_intensity_bps: u16 },
    /// Triggered an Essex Crystal Masterwork finisher VFX cue.
    TriggeredEssexCrystalFinisher,
    /// Completed a spectacle combat encounter with `ReducedMotion` enabled.
    CompletedReducedMotionSpectacle,
}

/// Typed errors returned by [`LapidaryDraftProgressionState`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LapidaryTrackError {
    /// Quest identifier was not found.
    #[error("lapidary quest `{quest_id}` not found")]
    QuestNotFound {
        /// Missing quest ID.
        quest_id: String,
    },
    /// Quest has not yet reached completion target.
    #[error("lapidary quest `{quest_id}` is incomplete ({progress}/{target})")]
    QuestIncomplete {
        /// Target quest ID.
        quest_id: String,
        /// Current progress.
        progress: u32,
        /// Required target.
        target: u32,
    },
    /// Quest reward was already claimed.
    #[error("lapidary quest `{quest_id}` reward is already claimed")]
    QuestAlreadyClaimed {
        /// Duplicate quest ID.
        quest_id: String,
    },
    /// Requested mastery tier level does not exist.
    #[error("intaglio mastery level {level} is invalid (expected 1..={max})")]
    InvalidMasteryLevel {
        /// Invalid level.
        level: u8,
        /// Maximum valid level.
        max: u8,
    },
    /// Mastery tier has not been unlocked by XP yet.
    #[error("intaglio mastery level {requested} is locked (current level {current})")]
    MasteryLevelLocked {
        /// Requested level.
        requested: u8,
        /// Current unlocked level.
        current: u8,
    },
    /// Optional cosmetic pass is required for this cosmetic tier.
    #[error("cosmetic pass is required to claim cosmetic tier {level}")]
    CosmeticPassRequired {
        /// Target level.
        level: u8,
    },
    /// Mastery tier reward was already claimed.
    #[error("intaglio mastery level {level} reward is already claimed")]
    MasteryTierAlreadyClaimed {
        /// Duplicate level.
        level: u8,
    },
}

/// Guaranteed zero competitive pay-to-win power bonus for any mastery tier or pass state.
#[must_use]
pub const fn competitive_power_bonus_bps(
    _reward_kind: IntaglioRewardKind,
    _paid_pass_active: bool,
) -> u16 {
    0
}

/// Guaranteed starter-deck independence for any mastery tier or pass state.
#[must_use]
pub const fn reward_gates_starter_deck(
    _reward_kind: IntaglioRewardKind,
    _paid_pass_active: bool,
) -> bool {
    false
}

/// Monotonic saturating XP accumulation helper.
#[must_use]
pub const fn apply_xp_monotonic(current_xp: u64, delta_xp: u32) -> u64 {
    current_xp.saturating_add(delta_xp as u64)
}

/// Computes the deterministic Intaglio Mastery level (`1..=MAX_INTAGLIO_MASTERY_LEVEL`) from total XP.
#[must_use]
pub const fn mastery_level_for_xp(total_xp: u64) -> u8 {
    let earned = total_xp / INTAGLIO_XP_PER_LEVEL;
    let max_zero_based = (MAX_INTAGLIO_MASTERY_LEVEL as u64) - 1;
    let clamped = if earned > max_zero_based {
        max_zero_based
    } else {
        earned
    };
    (clamped as u8) + 1
}

/// Returns the default daily Lapidary Extraction quests.
#[must_use]
pub fn default_lapidary_daily_quests() -> Vec<LapidaryQuest> {
    vec![
        LapidaryQuest {
            quest_id: "lap-daily-extract-3".to_owned(),
            cadence: LapidaryQuestCadence::Daily,
            kind: LapidaryQuestKind::ExtractSecuredLots,
            title: "Extract 3 Secured Mineral Lots".to_owned(),
            progress: 0,
            target: 3,
            xp_reward: 250,
            cosmetic_tokens: 10,
            claimed: false,
        },
        LapidaryQuest {
            quest_id: "lap-daily-facet-2".to_owned(),
            cadence: LapidaryQuestCadence::Daily,
            kind: LapidaryQuestKind::FacetGemstones,
            title: "Facet 2 Gemstones at the Bench".to_owned(),
            progress: 0,
            target: 2,
            xp_reward: 200,
            cosmetic_tokens: 8,
            claimed: false,
        },
        LapidaryQuest {
            quest_id: "lap-daily-starter-safe".to_owned(),
            cadence: LapidaryQuestCadence::Daily,
            kind: LapidaryQuestKind::ProtectStarterFloor,
            title: "Complete a Run With Starter Floor Intact".to_owned(),
            progress: 0,
            target: 1,
            xp_reward: 150,
            cosmetic_tokens: 5,
            claimed: false,
        },
    ]
}

/// Returns the default weekly Lapidary Extraction quests.
#[must_use]
pub fn default_lapidary_weekly_quests() -> Vec<LapidaryQuest> {
    vec![
        LapidaryQuest {
            quest_id: "lap-weekly-intaglio-2".to_owned(),
            cadence: LapidaryQuestCadence::Weekly,
            kind: LapidaryQuestKind::ForgeIntaglioCarving,
            title: "Forge 2 Intaglio Carvings".to_owned(),
            progress: 0,
            target: 2,
            xp_reward: 600,
            cosmetic_tokens: 25,
            claimed: false,
        },
        LapidaryQuest {
            quest_id: "lap-weekly-storm-3".to_owned(),
            cadence: LapidaryQuestCadence::Weekly,
            kind: LapidaryQuestKind::SurviveStormRun,
            title: "Survive 3 Heavy Storm Encounters".to_owned(),
            progress: 0,
            target: 3,
            xp_reward: 500,
            cosmetic_tokens: 20,
            claimed: false,
        },
    ]
}

/// Returns the default Commander Draft, Sealed, Cube, and 4-player pod milestones.
#[must_use]
pub fn default_draft_and_pod_milestones() -> Vec<DraftMilestone> {
    vec![
        DraftMilestone {
            milestone_id: "ms-commander-draft-20".to_owned(),
            kind: DraftMilestoneKind::CommanderDraft20Card,
            title: "Complete a 20-Card 2-Pick Commander Draft".to_owned(),
            progress: 0,
            target: 1,
            xp_reward: 400,
            unlock_design_id: Some("design-signet-draft".to_owned()),
            unlocked: false,
        },
        DraftMilestone {
            milestone_id: "ms-commander-sealed-6".to_owned(),
            kind: DraftMilestoneKind::CommanderSealed6Pack,
            title: "Complete a 6-Pack Commander Sealed Event".to_owned(),
            progress: 0,
            target: 1,
            xp_reward: 400,
            unlock_design_id: None,
            unlocked: false,
        },
        DraftMilestone {
            milestone_id: "ms-planar-cube-draft".to_owned(),
            kind: DraftMilestoneKind::HsrPlanarCubeDraft,
            title: "Draft an HSR Planar Cube Pod".to_owned(),
            progress: 0,
            target: 1,
            xp_reward: 450,
            unlock_design_id: Some("design-astral-rosette".to_owned()),
            unlocked: false,
        },
        DraftMilestone {
            milestone_id: "ms-win-4p-pod".to_owned(),
            kind: DraftMilestoneKind::WinFourPlayerPod,
            title: "Win a 4-Player Commander Pod".to_owned(),
            progress: 0,
            target: 1,
            xp_reward: 500,
            unlock_design_id: None,
            unlocked: false,
        },
        DraftMilestone {
            milestone_id: "ms-cast-both-partners".to_owned(),
            kind: DraftMilestoneKind::CastBothPartners,
            title: "Cast Both Partner Commanders in One Match".to_owned(),
            progress: 0,
            target: 1,
            xp_reward: 350,
            unlock_design_id: None,
            unlocked: false,
        },
    ]
}

/// Returns the default weather and thunder spectacle achievements.
#[must_use]
pub fn default_spectacle_achievements() -> Vec<SpectacleAchievement> {
    vec![
        SpectacleAchievement {
            achievement_id: "ach-thunder-finisher".to_owned(),
            kind: SpectacleAchievementKind::LethalThunderFinisher,
            title: "Echoes at 343 m/s".to_owned(),
            xp_reward: 350,
            cosmetic_title: "Stormbreaker".to_owned(),
            unlocked: false,
        },
        SpectacleAchievement {
            achievement_id: "ach-severe-rain-win".to_owned(),
            kind: SpectacleAchievementKind::SevereRainVictory,
            title: "Victory Through the Squall".to_owned(),
            xp_reward: 300,
            cosmetic_title: "Rainborne".to_owned(),
            unlocked: false,
        },
        SpectacleAchievement {
            achievement_id: "ach-essex-finisher".to_owned(),
            kind: SpectacleAchievementKind::EssexCrystalFinisher,
            title: "Masterwork Refraction".to_owned(),
            xp_reward: 500,
            cosmetic_title: "Grand Lapidary".to_owned(),
            unlocked: false,
        },
        SpectacleAchievement {
            achievement_id: "ach-accessible-spectacle".to_owned(),
            kind: SpectacleAchievementKind::AccessibleSpectacleComplete,
            title: "Steady Horizon".to_owned(),
            xp_reward: 250,
            cosmetic_title: "Calm Tactician".to_owned(),
            unlocked: false,
        },
    ]
}

/// Builds the default 20-tier strictly cosmetic / permanent-design Intaglio Mastery track.
#[must_use]
pub fn default_intaglio_mastery_track() -> Vec<IntaglioMasteryTier> {
    let mut tiers = Vec::with_capacity(usize::from(MAX_INTAGLIO_MASTERY_LEVEL));
    for level in 1..=MAX_INTAGLIO_MASTERY_LEVEL {
        let (reward_kind, learned_design_id, reward_label) = match level {
            5 => (
                IntaglioRewardKind::PermanentCarvingDesign,
                Some("design-front-signet-crest".to_owned()),
                "Front Signet Crest Schematic".to_owned(),
            ),
            10 => (
                IntaglioRewardKind::PermanentCarvingDesign,
                Some("design-reverse-pavilion-profile".to_owned()),
                "Reverse Pavilion Profile Schematic".to_owned(),
            ),
            20 => (
                IntaglioRewardKind::PermanentCarvingDesign,
                Some("design-essex-crystal-master".to_owned()),
                "Master Essex Crystal Schematic".to_owned(),
            ),
            n if n % 4 == 0 => (
                IntaglioRewardKind::CosmeticFoilPreset,
                None,
                format!("Spectral Foil Preset Tier {n}"),
            ),
            n if n % 3 == 0 => (
                IntaglioRewardKind::CosmeticPlaymat,
                None,
                format!("Lapidary Bench Playmat Tier {n}"),
            ),
            n if n % 2 == 0 => (
                IntaglioRewardKind::CosmeticSleeve,
                None,
                format!("Faceted Sleeve Tier {n}"),
            ),
            n => (
                IntaglioRewardKind::CosmeticTitle,
                None,
                format!("Lapidary Title Tier {n}"),
            ),
        };

        tiers.push(IntaglioMasteryTier {
            level,
            reward_label,
            reward_kind,
            learned_design_id,
            requires_cosmetic_pass: level % 5 == 0 && level < 20,
            competitive_power_bonus_bps: competitive_power_bonus_bps(reward_kind, level % 5 == 0),
            gates_starter_deck: reward_gates_starter_deck(reward_kind, level % 5 == 0),
            claimed: false,
        });
    }
    tiers
}

/// Complete deterministic progression state for Lapidary quests, draft milestones,
/// spectacle achievements, and permanent Intaglio mastery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryDraftProgressionState {
    /// Active daily and weekly Lapidary Extraction quests.
    pub quests: Vec<LapidaryQuest>,
    /// Cumulative Draft, Sealed, Cube, and 4-player pod milestones.
    pub milestones: Vec<DraftMilestone>,
    /// Weather and thunder spectacle achievements.
    pub spectacle_achievements: Vec<SpectacleAchievement>,
    /// 20-tier strictly cosmetic / permanent-design Intaglio Mastery track.
    pub mastery_tiers: Vec<IntaglioMasteryTier>,
    /// Append-only permanently learned designs (never removed on wipe or ante loss).
    pub learned_designs: BTreeSet<String>,
    /// Cumulative cosmetic titles earned from achievements.
    pub unlocked_titles: BTreeSet<String>,
    /// Monotonic cumulative Intaglio Mastery XP.
    pub mastery_xp_total: u64,
    /// Cumulative cosmetic tokens earned.
    pub cosmetic_tokens: u64,
    /// Whether optional cosmetic pass lane is owned (grants zero competitive power).
    pub cosmetic_pass_owned: bool,
}

impl Default for LapidaryDraftProgressionState {
    fn default() -> Self {
        let mut quests = default_lapidary_daily_quests();
        quests.extend(default_lapidary_weekly_quests());
        Self {
            quests,
            milestones: default_draft_and_pod_milestones(),
            spectacle_achievements: default_spectacle_achievements(),
            mastery_tiers: default_intaglio_mastery_track(),
            learned_designs: BTreeSet::new(),
            unlocked_titles: BTreeSet::new(),
            mastery_xp_total: 0,
            cosmetic_tokens: 0,
            cosmetic_pass_owned: false,
        }
    }
}

impl LapidaryDraftProgressionState {
    /// Current unlocked Intaglio Mastery level (`1..=MAX_INTAGLIO_MASTERY_LEVEL`).
    #[must_use]
    pub const fn current_mastery_level(&self) -> u8 {
        mastery_level_for_xp(self.mastery_xp_total)
    }

    /// Processes a [`LapidaryTrackEvent`], updating quests, milestones, and achievements monotonically.
    pub fn apply_event(&mut self, event: &LapidaryTrackEvent) {
        match *event {
            LapidaryTrackEvent::ExtractedSecuredLots { count } => {
                self.advance_quests(LapidaryQuestKind::ExtractSecuredLots, count);
            }
            LapidaryTrackEvent::FacetedGemstones { count } => {
                self.advance_quests(LapidaryQuestKind::FacetGemstones, count);
            }
            LapidaryTrackEvent::ForgedIntaglioCarving { count } => {
                self.advance_quests(LapidaryQuestKind::ForgeIntaglioCarving, count);
            }
            LapidaryTrackEvent::CompletedRunWithStarterFloor => {
                self.advance_quests(LapidaryQuestKind::ProtectStarterFloor, 1);
            }
            LapidaryTrackEvent::SurvivedStormRun => {
                self.advance_quests(LapidaryQuestKind::SurviveStormRun, 1);
            }
            LapidaryTrackEvent::CompletedCommanderDraft => {
                self.advance_milestone(DraftMilestoneKind::CommanderDraft20Card, 1);
            }
            LapidaryTrackEvent::CompletedCommanderSealed => {
                self.advance_milestone(DraftMilestoneKind::CommanderSealed6Pack, 1);
            }
            LapidaryTrackEvent::CompletedHsrPlanarCube => {
                self.advance_milestone(DraftMilestoneKind::HsrPlanarCubeDraft, 1);
            }
            LapidaryTrackEvent::WonFourPlayerPod => {
                self.advance_milestone(DraftMilestoneKind::WinFourPlayerPod, 1);
            }
            LapidaryTrackEvent::CastBothPartners => {
                self.advance_milestone(DraftMilestoneKind::CastBothPartners, 1);
            }
            LapidaryTrackEvent::TriggeredLethalThunderFinisher => {
                self.unlock_spectacle(SpectacleAchievementKind::LethalThunderFinisher);
            }
            LapidaryTrackEvent::WonInSevereRain { rain_intensity_bps } => {
                if rain_intensity_bps >= 7_500 {
                    self.unlock_spectacle(SpectacleAchievementKind::SevereRainVictory);
                }
            }
            LapidaryTrackEvent::TriggeredEssexCrystalFinisher => {
                self.unlock_spectacle(SpectacleAchievementKind::EssexCrystalFinisher);
            }
            LapidaryTrackEvent::CompletedReducedMotionSpectacle => {
                self.unlock_spectacle(SpectacleAchievementKind::AccessibleSpectacleComplete);
            }
        }
    }

    /// Claims a completed quest reward, failing closed if missing, incomplete, or already claimed.
    pub fn claim_quest_reward(&mut self, quest_id: &str) -> Result<(u32, u32), LapidaryTrackError> {
        let Some(quest) = self.quests.iter_mut().find(|q| q.quest_id == quest_id) else {
            return Err(LapidaryTrackError::QuestNotFound {
                quest_id: quest_id.to_owned(),
            });
        };
        if quest.claimed {
            return Err(LapidaryTrackError::QuestAlreadyClaimed {
                quest_id: quest_id.to_owned(),
            });
        }
        if !quest.is_complete() {
            return Err(LapidaryTrackError::QuestIncomplete {
                quest_id: quest_id.to_owned(),
                progress: quest.progress,
                target: quest.target,
            });
        }

        quest.claimed = true;
        let xp = quest.xp_reward;
        let tokens = quest.cosmetic_tokens;
        self.mastery_xp_total = apply_xp_monotonic(self.mastery_xp_total, xp);
        self.cosmetic_tokens = self.cosmetic_tokens.saturating_add(u64::from(tokens));
        Ok((xp, tokens))
    }

    /// Claims an unlocked Intaglio Mastery tier reward and appends any learned design permanently.
    pub fn claim_mastery_tier(
        &mut self,
        level: u8,
    ) -> Result<Option<LearnedDesignReward>, LapidaryTrackError> {
        if level == 0 || level > MAX_INTAGLIO_MASTERY_LEVEL {
            return Err(LapidaryTrackError::InvalidMasteryLevel {
                level,
                max: MAX_INTAGLIO_MASTERY_LEVEL,
            });
        }
        let current = self.current_mastery_level();
        let Some(tier) = self.mastery_tiers.iter_mut().find(|t| t.level == level) else {
            return Err(LapidaryTrackError::InvalidMasteryLevel {
                level,
                max: MAX_INTAGLIO_MASTERY_LEVEL,
            });
        };
        if level > current {
            return Err(LapidaryTrackError::MasteryLevelLocked {
                requested: level,
                current,
            });
        }
        if tier.requires_cosmetic_pass && !self.cosmetic_pass_owned {
            return Err(LapidaryTrackError::CosmeticPassRequired { level });
        }
        if tier.claimed {
            return Err(LapidaryTrackError::MasteryTierAlreadyClaimed { level });
        }

        tier.claimed = true;
        let reward = tier.learned_design_id.clone().map(|id| {
            let _ = self.learned_designs.insert(id.clone());
            LearnedDesignReward::permanent(id)
        });
        Ok(reward)
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the canonical JSON snapshot.
    ///
    /// Returns `0` only if JSON serialization fails (unreachable for valid ASCII structs).
    #[must_use]
    pub fn deterministic_digest(&self) -> u64 {
        serde_json::to_vec(self)
            .map(|bytes| fnv1a_64(&bytes))
            .unwrap_or(0)
    }

    fn advance_quests(&mut self, kind: LapidaryQuestKind, count: u32) {
        if count == 0 {
            return;
        }
        for quest in &mut self.quests {
            if quest.kind == kind && !quest.claimed {
                quest.progress = quest.progress.saturating_add(count).min(quest.target);
            }
        }
    }

    fn advance_milestone(&mut self, kind: DraftMilestoneKind, count: u32) {
        if count == 0 {
            return;
        }
        for ms in &mut self.milestones {
            if ms.target > 0 && ms.kind == kind && !ms.unlocked {
                ms.progress = ms.progress.saturating_add(count).min(ms.target);
                if ms.progress >= ms.target {
                    ms.unlocked = true;
                    self.mastery_xp_total = apply_xp_monotonic(self.mastery_xp_total, ms.xp_reward);
                    if let Some(design_id) = &ms.unlock_design_id {
                        let _ = self.learned_designs.insert(design_id.clone());
                    }
                }
            }
        }
    }

    fn unlock_spectacle(&mut self, kind: SpectacleAchievementKind) {
        for ach in &mut self.spectacle_achievements {
            if ach.kind == kind && !ach.unlocked {
                ach.unlocked = true;
                self.mastery_xp_total = apply_xp_monotonic(self.mastery_xp_total, ach.xp_reward);
                let _ = self.unlocked_titles.insert(ach.cosmetic_title.clone());
            }
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_xp_monotonic_and_level_bounded() {
        let base_xp = u64::from(kani::any::<u32>());
        let delta_xp = kani::any::<u32>();
        let next_xp = apply_xp_monotonic(base_xp, delta_xp);
        assert!(next_xp >= base_xp);

        let lvl_before = mastery_level_for_xp(base_xp);
        let lvl_after = mastery_level_for_xp(next_xp);
        assert!((1..=MAX_INTAGLIO_MASTERY_LEVEL).contains(&lvl_before));
        assert!((1..=MAX_INTAGLIO_MASTERY_LEVEL).contains(&lvl_after));
        assert!(lvl_before <= lvl_after);
    }

    #[kani::proof]
    fn verify_no_competitive_pay_to_win_bonus() {
        let kind = IntaglioRewardKind::from_u8_mod(kani::any::<u8>());
        let paid = kani::any::<bool>();
        assert_eq!(competitive_power_bonus_bps(kind, paid), 0);
        assert!(!reward_gates_starter_deck(kind, paid));

        let reward = LearnedDesignReward::permanent("design-test");
        assert!(reward.is_permanent);
    }
}
