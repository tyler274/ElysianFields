//! MTG Arena-style 5-chapter hand-holding interactive onboarding tutorial engine.
//!
//! Provides a pure-Rust, `wasm32-unknown-unknown`-compatible guided flow featuring:
//! - Five progressive chapters framed by dry, spoiler-safe commentary from Dan Heng,
//!   Himeko, and Stelle:
//!   1. Lands, Mana & Casting
//!   2. Combat, Blocking & Keywords
//!   3. Instant Speed & The Stack
//!   4. Commander & The Command Zone
//!   5. Deckbuilding, Imports & Rule-0
//! - Exact UI [`SpotlightHighlight`] prompts pointing to the next control to click.
//! - Mistake-forgiving pause explanations with zero-penalty `UndoLastStep` recovery and
//!   3-tier escalating [`HintTier`] coaching (`Nudge -> Specific -> ShowExactClick`).
//! - Deterministic scripted opponent turns between player steps.
//! - JSON-serializable [`TutorialProgressSave`] persistence and deterministic digests.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod chapters;
pub mod commander_onboarding_lessons;
pub mod engine;
pub mod showcase;
pub mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    InteractiveTutorialBevyPlugin, InteractiveTutorialState, TutorialActionErrorEvent,
    TutorialSpotlightAnchor, TutorialSpotlightClickedEvent, TutorialStartChapterEvent,
    TutorialSubmitCommandEvent,
};
pub use chapters::{ChapterSpec, ChapterStepSpec, chapter_spec, ordered_chapter_specs};
pub use commander_onboarding_lessons::{
    ONBOARDING_MODULE_COUNT, OnboardingModuleId, OnboardingModuleSpec, OnboardingStepOutcome,
    OnboardingStepSpec, OnboardingTrackState, STEPS_PER_ONBOARDING_MODULE, TOTAL_ONBOARDING_STEPS,
    default_onboarding_modules, latch_completed_step, model_skip_tutorial_transition,
    onboarding_fnv1a_64,
};
pub use engine::{InteractiveTutorialEngine, MistakeState};
pub use showcase::{
    ChapterShowcaseResult, InteractiveTutorialShowcase, showcase_interactive_tutorial,
    showcase_interactive_tutorial_json,
};
pub use types::{
    ArrowDirection, BoardSnapshot, ChapterProgressRecord, ChapterSummary, CoachMessage,
    DeckIssueKind, DeckValidationIssue, HintPayload, HintTier, LethalPreview, NarratorPersona,
    PlayerStepCommand, PulseHint, ScriptedOpponentEvent, SpotlightHighlight, StackEntry,
    StepOutcome, TutorialCardRef, TutorialChapterId, TutorialError, TutorialPhase,
    TutorialProgressSave,
};
