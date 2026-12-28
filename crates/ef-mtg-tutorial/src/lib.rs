//! Headless progressive tutorial curriculum and adaptive new-player guidance director.
//!
//! Provides four live-switchable [`GuidanceLevel`] tiers, the five-lesson Herta Space
//! Station guided curriculum, hesitation and wrong-click gentle recovery coaching, and
//! deterministic `serde` snapshot support without any rendering or audio dependencies.

#![forbid(unsafe_code)]

pub mod commander_priority_scenarios;
pub mod curriculum;
pub mod director;
pub mod guidance;

pub use commander_priority_scenarios::{
    COLOR_BIT_B, COLOR_BIT_G, COLOR_BIT_R, COLOR_BIT_U, COLOR_BIT_W, COLOR_MASK_ALL,
    COMMANDER_SCENARIO_COUNT, COMMANDER_TAX_PER_PRIOR_CAST, COMMANDER_TUTORIAL_SEAT_COUNT,
    CommanderCastCheck, CommanderScenarioDeckState, CommanderScenarioId, CommanderScenarioSpec,
    MAX_COMPLETION_BPS, STEPS_PER_SCENARIO, ScenarioAction, ScenarioStepSpec, StepEvalOutcome,
    TOTAL_SCENARIO_STEPS, apnap_seating_order, commander_tax_mana, compute_completion_ratio_bps,
    default_commander_scenario_deck, evaluate_commander_cast_legality, has_four_distinct_seats,
    is_color_identity_legal, validate_apnap_trigger_order,
};
pub use curriculum::{LessonId, LessonSpec, LessonStep, TutorialCurriculum};
pub use director::{
    COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD, DEFAULT_HESITATION_THRESHOLD_SECS,
    DEFAULT_MASTERY_STREAK_THRESHOLD, DirectorError, GuidanceDirector, MAX_DIRECTOR_SNAPSHOT_BYTES,
};
pub use guidance::{
    GuidanceLevel, HighlightTarget, HintTriggerReason, PlayerEvent, TutorialPrompt,
};
