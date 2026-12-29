//! Guided HSR story duels with adaptive `GuidanceLevel` hand-holding and single-fire
//! Boss Phase 2 triggers across all five playable worlds.
#![forbid(unsafe_code)]

pub mod encounters;
pub mod guidance;
pub mod runner;
pub mod spoiler_firewall_and_branch_bounds;

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    StoryBossPhaseBanner, StoryBossPhaseTransitionMsg, StoryCampaignBevyPlugin,
    StoryCampaignCommandEvent, StoryCampaignResource, StoryCampaignScreenState,
    StoryCampaignSystemSet, StoryCampaignUiRoot, StoryEncounterHeaderText, StoryGuidanceTipPanel,
    StoryOutcomeText, StoryWorldBadge,
};

use ef_campaign_meta::WorldArc;
use serde::{Deserialize, Serialize};

pub use encounters::{
    BossPhaseState, BossPhaseTransitionEvent, BossPhaseTrigger, StoryEncounterSpec,
    canonical_story_encounters, encounter_for_world, find_encounter, find_story_card_by_name,
    story_campaign_catalog,
};
pub use guidance::{
    ContextualStepTip, GuidanceLevel, GuidanceState, HighlightedLegalPlay, SafeUndoOffer,
    SafeUndoReason,
};
pub use runner::{
    BOSS_SEAT_ID, EncounterOutcome, PLAYER_SEAT_ID, StoryCampaignError, StoryEncounterSession,
};
pub use spoiler_firewall_and_branch_bounds::{
    BOOK_5A_UNLOCK_INDEX, MAX_CHAPTERS_PER_BOOK, MAX_STORY_BOOK_INDEX, MAX_STORY_BRANCH_DEPTH,
    SPOILER_REDACTED_MARKER, STORY_SPOILER_KANI_HARNESS_COUNT, SpoilerFirewallError,
    StoryBranchState, StoryCursor, StoryLoreEntry, StorySpoilerGate, filter_lore_entries_at_cursor,
    is_line_spoiler_blocked_pure, is_story_entry_visible_pure, scrub_lore_line_at_cursor,
    text_contains_gated_name,
};

/// Aggregated deterministic report covering all five playable HSR story encounters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryCampaignReport {
    /// Total encounters executed (`5`).
    pub encounters_completed: usize,
    /// Distinct world arcs covered in progression order.
    pub worlds_covered: Vec<WorldArc>,
    /// Combined XP awarded across all five encounters.
    pub total_xp_awarded: u32,
    /// Combined unlocked `ef-hsr-sets` card IDs across all five encounters.
    pub total_cards_unlocked: usize,
    /// Combined contextual tips emitted across all five encounters.
    pub total_tips_shown: u32,
    /// Combined safe undo offers emitted across all five encounters.
    pub total_undo_offers_made: u32,
    /// Number of encounters whose Boss Phase 2 trigger fired cleanly.
    pub boss_phase2_triggers: usize,
    /// Per-encounter outcomes in canonical world order.
    pub outcomes: Vec<EncounterOutcome>,
}

/// Runs all five canonical world encounters deterministically and returns a summary report.
///
/// # Panics
///
/// Panics only if an internal canonical encounter deck or `MatchController` transition fails.
#[must_use]
pub fn run_story_campaign_showcase() -> StoryCampaignReport {
    let encounters = canonical_story_encounters();
    let mut outcomes = Vec::with_capacity(encounters.len());
    let mut worlds_covered = Vec::with_capacity(encounters.len());
    let mut total_xp_awarded = 0u32;
    let mut total_cards_unlocked = 0usize;
    let mut total_tips_shown = 0u32;
    let mut total_undo_offers_made = 0u32;
    let mut boss_phase2_triggers = 0usize;

    for (idx, spec) in encounters.into_iter().enumerate() {
        let seed = 0x5702_CAFE_0001u64.wrapping_add(idx as u64);
        let guidance_level = spec.recommended_guidance;
        let mut session = StoryEncounterSession::start(spec, seed, guidance_level)
            .expect("canonical story encounter must start cleanly");
        let outcome = session
            .play_deterministic_showcase()
            .expect("canonical story encounter showcase must complete cleanly");

        worlds_covered.push(outcome.world);
        total_xp_awarded = total_xp_awarded.saturating_add(outcome.xp_awarded);
        total_cards_unlocked = total_cards_unlocked.saturating_add(outcome.cards_unlocked.len());
        total_tips_shown = total_tips_shown.saturating_add(outcome.tips_shown);
        total_undo_offers_made = total_undo_offers_made.saturating_add(outcome.undo_offers_made);
        if outcome.boss_phase2_triggered {
            boss_phase2_triggers = boss_phase2_triggers.saturating_add(1);
        }
        outcomes.push(outcome);
    }

    StoryCampaignReport {
        encounters_completed: outcomes.len(),
        worlds_covered,
        total_xp_awarded,
        total_cards_unlocked,
        total_tips_shown,
        total_undo_offers_made,
        boss_phase2_triggers,
        outcomes,
    }
}
