//! Interactive step-by-step guided tutorial coach for turn structure, stack/priority,
//! combat, Commander, and HSR Path mechanics.
//!
//! Bridges `ef-mtg-tutorial`, `ef-story-campaign-ux`, `ef-interactive-duel`, and
//! `ef-playable-shell` with unlimited zero-punishment undo checkpoints, 4-tier adaptive
//! hint escalation (`Nudge -> Highlight -> Explain -> AutoDemonstrate`), and non-punitive
//! mastery tracking.

#![forbid(unsafe_code)]

pub mod coach;
pub mod error;
pub mod lessons;
pub mod report;
pub mod step_gate_and_skip_unlock_bounds;
pub mod story_to_commander_tactics;

pub use coach::{
    AutoDemoOutcome, CheckpointSummary, CoachMasterySummary, CoachSessionSnapshot, LessonMastery,
    MasteryTier, StepEvaluation, TutorialCoachSession, UndoOutcome,
};
pub use error::TutorialCoachError;
pub use lessons::{
    AdaptiveHint, CoachLesson, CoachLessonKind, CoachStep, HintTier, StepHintLadder,
    canonical_coach_lessons, coach_lesson, ordered_tutorial_curriculum,
};
pub use report::{
    LessonShowcaseOutcome, TutorialCampaignCoachReport, run_tutorial_campaign_coach_showcase,
    run_tutorial_campaign_coach_showcase_json,
};
pub use step_gate_and_skip_unlock_bounds::{
    DEFAULT_HINT_COOLDOWN_MS, MAX_HINT_COOLDOWN_MS, MAX_TUTORIAL_STEPS, MIN_HINT_COOLDOWN_MS,
    StepGateError, TUTORIAL_STEP_GATE_KANI_HARNESS_COUNT, TutorialStepGateState,
    clamp_hint_cooldown_ms_pure, is_feature_unlocked_pure, try_complete_step_pure,
    try_request_hint_pure, try_skip_all_tutorial_pure, tutorial_gate_digest,
};
pub use story_to_commander_tactics::{
    CommanderTacticDomain, CommanderTacticsReport, CommanderTacticsTip,
    ENCOUNTER_FLAG_ANTE_ENABLED, ENCOUNTER_FLAG_DECKLIST_PRIVACY_OPEN,
    ENCOUNTER_FLAG_UNSLOTTED_GEM_SOCKET, ENCOUNTER_FLAG_USING_STARTER_DECK, MAX_HINT_PRIORITY_BPS,
    MAX_STORY_BOOK_INDEX, STORY_BOOK_5A_INDEX, StoryEncounterContext, TACTICS_SPOILER_MARKER,
    clamp_story_book_index, compute_hint_priority_bps, generate_commander_tactics_report,
    is_story_book_spoiler_gated,
};
