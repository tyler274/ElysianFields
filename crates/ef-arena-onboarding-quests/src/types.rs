use serde::{Deserialize, Serialize};

/// Canonical commercial-safe frame narrator display name.
pub const FRAME_NARRATOR_NAME: &str = "Aha \u{00B7} Calibre narrator";
/// Canonical commercial-safe frame narrator voice identifier.
pub const FRAME_NARRATOR_ID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Five colors of Magic paired with HSR mentor paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl ManaColor {
    /// Ordered canonical list matching the 5-step Color Challenge sequence.
    pub const ALL: [ManaColor; 5] = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];

    /// Single-letter WUBRG code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            ManaColor::White => "W",
            ManaColor::Blue => "U",
            ManaColor::Black => "B",
            ManaColor::Red => "R",
            ManaColor::Green => "G",
        }
    }

    /// Human-readable color name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            ManaColor::White => "White",
            ManaColor::Blue => "Blue",
            ManaColor::Black => "Black",
            ManaColor::Red => "Red",
            ManaColor::Green => "Green",
        }
    }
}

/// Voice distribution licensing profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VoiceDistributionProfile {
    /// Public/commercial distribution: fails closed on cloned non-commercial voices.
    Commercial,
    /// Local/non-commercial builds: may use cloned mentor reference clips.
    NonCommercial,
}

/// Voice line reference carrying a mandatory commercial-safe narrator fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceLineRef {
    pub clip_id: String,
    pub speaker_id: String,
    pub speaker_name: String,
    pub non_commercial_only: bool,
    pub fallback_narrator_name: String,
    pub fallback_narrator_id: String,
}

impl VoiceLineRef {
    /// Construct a voice reference with the locked Aha commercial-safe fallback.
    #[must_use]
    pub fn with_narrator_fallback(
        clip_id: impl Into<String>,
        speaker_id: impl Into<String>,
        speaker_name: impl Into<String>,
        non_commercial_only: bool,
    ) -> Self {
        Self {
            clip_id: clip_id.into(),
            speaker_id: speaker_id.into(),
            speaker_name: speaker_name.into(),
            non_commercial_only,
            fallback_narrator_name: FRAME_NARRATOR_NAME.to_owned(),
            fallback_narrator_id: FRAME_NARRATOR_ID.to_owned(),
        }
    }

    /// True if the primary clip can be emitted directly under `profile`.
    #[must_use]
    pub const fn primary_allowed_for(&self, profile: VoiceDistributionProfile) -> bool {
        match profile {
            VoiceDistributionProfile::NonCommercial => true,
            VoiceDistributionProfile::Commercial => !self.non_commercial_only,
        }
    }

    /// Resolve the voice identifier to play under `profile`.
    /// Commercial builds fail closed to the Aha frame narrator when the clip is cloned.
    #[must_use]
    pub fn resolved_voice_id(&self, profile: VoiceDistributionProfile) -> &str {
        if self.primary_allowed_for(profile) {
            &self.speaker_id
        } else {
            &self.fallback_narrator_id
        }
    }

    /// Resolve the display speaker name under `profile`.
    #[must_use]
    pub fn resolved_voice_name(&self, profile: VoiceDistributionProfile) -> &str {
        if self.primary_allowed_for(profile) {
            &self.speaker_name
        } else {
            &self.fallback_narrator_name
        }
    }
}

/// HSR mentor assigned to guide one Color Challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrMentor {
    pub mentor_id: String,
    pub name: String,
    pub path_title: String,
    pub color: ManaColor,
    pub tagline: String,
    pub intro_voice: VoiceLineRef,
}

/// Progressive mechanic unlock tag taught during onboarding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MechanicTag {
    Vigilance,
    Blockers,
    LifeGain,
    CombatMath,
    Instants,
    StackPriority,
    CardDraw,
    SmartAutoPass,
    Removal,
    GraveyardValue,
    LifeAsResource,
    WardHexproof,
    Haste,
    DirectDamage,
    Tempo,
    AutoTapperOrdering,
    ManaRamp,
    BigCreatures,
    Trample,
    LondonMulliganCoach,
}

/// Step-by-step coach hint surfaced inside a lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachHint {
    pub tier: u8,
    pub headline: String,
    pub instruction: String,
    pub focus_zone: String,
}

/// Recovery guidance shown when a new player makes a suboptimal or illegal move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MistakeRecovery {
    pub trigger_code: String,
    pub diagnosis: String,
    pub recovery_step: String,
    pub allow_undo: bool,
}

/// Reward granted upon completing a lesson or Color Challenge finale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingReward {
    pub reward_id: String,
    pub starter_deck_id: Option<String>,
    pub wildcard_common: u32,
    pub wildcard_uncommon: u32,
    pub wildcard_rare: u32,
    pub wildcard_mythic: u32,
    pub mastery_xp: u32,
    pub cosmetic_ids: Vec<String>,
}

/// Game mode gated behind onboarding milestones (or veteran skip).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GameModeId {
    StandardQueue,
    DeckbuilderAdvanced,
    CommanderFourPlayerPod,
    RoguelikeDivergentUniverse,
}

/// Unlock gate rule for a game mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnlockGate {
    pub mode: GameModeId,
    pub required_challenges_completed: u32,
    pub required_lessons_completed: u32,
    pub allow_veteran_skip: bool,
    pub description: String,
}

/// A single guided lesson or mentor duel finale inside a Color Challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonNode {
    pub lesson_id: String,
    pub challenge_id: String,
    pub color: ManaColor,
    pub index_in_challenge: u8,
    pub is_finale: bool,
    pub title: String,
    pub objective: String,
    pub mechanic_tags: Vec<MechanicTag>,
    pub coach_hints: Vec<CoachHint>,
    pub mistake_recovery: MistakeRecovery,
    pub estimated_seconds: u32,
    pub narrator_cue: VoiceLineRef,
    pub reward_id: String,
}

/// One complete Color Challenge: 4 progressive lessons + 1 mentor duel finale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorChallenge {
    pub challenge_id: String,
    pub color: ManaColor,
    pub title: String,
    pub mentor: HsrMentor,
    pub starter_deck_id: String,
    pub lessons: Vec<LessonNode>,
    pub challenge_reward_id: String,
}

/// Complete immutable onboarding catalog across all 5 colors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingCatalog {
    pub schema_version: u32,
    pub challenges: Vec<ColorChallenge>,
    pub rewards: Vec<OnboardingReward>,
    pub unlock_gates: Vec<UnlockGate>,
}

impl OnboardingCatalog {
    /// Total number of non-finale lessons (expected: 20).
    #[must_use]
    pub fn lesson_count(&self) -> usize {
        self.challenges
            .iter()
            .flat_map(|c| c.lessons.iter())
            .filter(|l| !l.is_finale)
            .count()
    }

    /// Total number of mentor duel finales (expected: 5).
    #[must_use]
    pub fn finale_count(&self) -> usize {
        self.challenges
            .iter()
            .flat_map(|c| c.lessons.iter())
            .filter(|l| l.is_finale)
            .count()
    }

    /// Total lesson + finale nodes (expected: 25).
    #[must_use]
    pub fn total_node_count(&self) -> usize {
        self.challenges
            .iter()
            .map(|c| c.lessons.len())
            .fold(0_usize, usize::saturating_add)
    }

    /// Look up a challenge by ID.
    #[must_use]
    pub fn find_challenge(&self, challenge_id: &str) -> Option<&ColorChallenge> {
        self.challenges
            .iter()
            .find(|c| c.challenge_id == challenge_id)
    }

    /// Look up a lesson or finale node by ID.
    #[must_use]
    pub fn find_lesson(&self, lesson_id: &str) -> Option<&LessonNode> {
        self.challenges
            .iter()
            .flat_map(|c| c.lessons.iter())
            .find(|l| l.lesson_id == lesson_id)
    }

    /// Look up a reward definition by ID.
    #[must_use]
    pub fn find_reward(&self, reward_id: &str) -> Option<&OnboardingReward> {
        self.rewards.iter().find(|r| r.reward_id == reward_id)
    }

    /// Check whether a starter deck ID belongs to this catalog.
    #[must_use]
    pub fn contains_starter_deck(&self, deck_id: &str) -> bool {
        self.challenges.iter().any(|c| c.starter_deck_id == deck_id)
    }
}
