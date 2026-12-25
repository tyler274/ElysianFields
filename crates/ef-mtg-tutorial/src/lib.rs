//! Headless progressive tutorial curriculum and adaptive new-player guidance director.
//!
//! Provides four live-switchable [`GuidanceLevel`] tiers, the five-lesson Herta Space
//! Station guided curriculum, hesitation and wrong-click gentle recovery coaching, and
//! deterministic `serde` snapshot support without any rendering or audio dependencies.

pub mod curriculum;
pub mod director;
pub mod guidance;

pub use curriculum::{LessonId, LessonSpec, LessonStep, TutorialCurriculum};
pub use director::{
    COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD, DEFAULT_HESITATION_THRESHOLD_SECS,
    DEFAULT_MASTERY_STREAK_THRESHOLD, DirectorError, GuidanceDirector,
};
pub use guidance::{
    GuidanceLevel, HighlightTarget, HintTriggerReason, PlayerEvent, TutorialPrompt,
};
