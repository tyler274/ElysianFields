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
