//! 5-Step MTG Arena Color Challenge & HSR Trailblazer Guided Onboarding.
//!
//! Pure-Rust, `wasm32`-clean, integer-only onboarding catalog and save/resume
//! progression state machine with idempotent reward claiming, veteran 0 ms skip,
//! mode unlock gates, FNV-1a 64-bit digests, and commercial-safe Aha frame
//! narrator fallback tagging.

#![forbid(unsafe_code)]

mod catalog;
pub mod commander_feature_quests;
mod progress;
mod types;

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    OnboardingCommandEvent, OnboardingCompletedMsg, OnboardingHeaderText, OnboardingMentorCard,
    OnboardingNarratorFooter, OnboardingProgressText, OnboardingQuestsBevyPlugin,
    OnboardingQuestsResource, OnboardingQuestsSystemSet, OnboardingRewardClaimedMsg,
    OnboardingScreenState, OnboardingUiRoot, OnboardingVeteranSkipButton,
};

pub use catalog::default_onboarding_catalog;
pub use commander_feature_quests::{
    ALL_FEATURE_QUESTS_MASK, CommanderFeatureQuestLedger, FEATURE_QUEST_COUNT, FeatureClaimOutcome,
    FeatureClaimResult, FeatureQuestId, FeatureQuestLedgerMask, FeatureQuestSpec,
    default_feature_quest_specs,
};
pub use progress::{
    ClaimOutcome, CompletionOutcome, OnboardingError, OnboardingProgress, OnboardingStatus,
};
pub use types::{
    CoachHint, ColorChallenge, FRAME_NARRATOR_ID, FRAME_NARRATOR_NAME, GameModeId, HsrMentor,
    LessonNode, ManaColor, MechanicTag, MistakeRecovery, OnboardingCatalog, OnboardingReward,
    UnlockGate, VoiceDistributionProfile, VoiceLineRef,
};

use serde::{Deserialize, Serialize};

/// Deterministic showcase summary emitted by [`showcase_arena_onboarding`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingShowcase {
    pub challenge_count: usize,
    pub lesson_count: usize,
    pub finale_count: usize,
    pub white_blue_completion_bps: u32,
    pub unlocked_after_two_colors: Vec<GameModeId>,
    pub veteran_unlocked_modes: Vec<GameModeId>,
    pub veteran_starter_decks: usize,
    pub veteran_skip_latency_ms: u32,
    pub commercial_fallback_voice_id: String,
    pub guided_digest_hex: String,
    pub veteran_digest_hex: String,
}

/// Run a deterministic showcase of the 5-Color HSR onboarding flow.
#[must_use]
pub fn showcase_arena_onboarding() -> OnboardingShowcase {
    let catalog = default_onboarding_catalog();
    let mut guided = OnboardingProgress::new("trailblazer.showcase");
    for color_id in ["ch.w", "ch.u"] {
        if let Some(challenge) = catalog.find_challenge(color_id) {
            for lesson in &challenge.lessons {
                let _ = guided.record_lesson_completion(&catalog, &lesson.lesson_id);
                let _ = guided.claim_reward(&catalog, &lesson.reward_id);
            }
            let _ = guided.claim_reward(&catalog, &challenge.challenge_reward_id);
        }
    }

    let mut veteran = OnboardingProgress::new("trailblazer.veteran");
    let veteran_starter_decks = veteran.skip_tutorial(&catalog);

    let sample_voice = catalog
        .challenges
        .first()
        .map(|c| {
            c.mentor
                .intro_voice
                .resolved_voice_id(VoiceDistributionProfile::Commercial)
        })
        .unwrap_or(FRAME_NARRATOR_ID);

    OnboardingShowcase {
        challenge_count: catalog.challenges.len(),
        lesson_count: catalog.lesson_count(),
        finale_count: catalog.finale_count(),
        white_blue_completion_bps: guided.completion_bps(&catalog),
        unlocked_after_two_colors: guided.unlocked_modes(&catalog),
        veteran_unlocked_modes: veteran.unlocked_modes(&catalog),
        veteran_starter_decks,
        veteran_skip_latency_ms: veteran.skip_latency_ms,
        commercial_fallback_voice_id: sample_voice.to_owned(),
        guided_digest_hex: guided.digest_hex(),
        veteran_digest_hex: veteran.digest_hex(),
    }
}

#[cfg(test)]
mod tests;
