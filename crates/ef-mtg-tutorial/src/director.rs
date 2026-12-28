//! Stateful headless director coordinating lessons, adaptive hints, and snapshots.

use ef_mtg_rules::{GameState, PlayerId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::curriculum::{LessonId, LessonSpec, LessonStep, TutorialCurriculum};
use crate::guidance::{GuidanceLevel, HintTriggerReason, PlayerEvent, TutorialPrompt};

/// Default pause duration (in seconds) before hesitation coaching activates.
pub const DEFAULT_HESITATION_THRESHOLD_SECS: u32 = 12;

/// Clean consecutive goal matches before offering an optional step-down suggestion.
pub const DEFAULT_MASTERY_STREAK_THRESHOLD: u32 = 4;

/// Wrong-move count that wakes [`GuidanceLevel::CoachOnDemand`] automatically.
pub const COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD: u32 = 2;

/// Maximum permitted raw JSON byte length for [`GuidanceDirector::from_snapshot_json`] (1 MiB).
pub const MAX_DIRECTOR_SNAPSHOT_BYTES: usize = 1024 * 1024;

/// Typed errors emitted by [`GuidanceDirector`] operations.
#[derive(Debug, Error)]
pub enum DirectorError {
    /// Requested lesson is not present in the active curriculum.
    #[error("unknown tutorial lesson `{lesson}`")]
    UnknownLesson {
        /// Missing lesson identifier.
        lesson: LessonId,
    },
    /// Serialized snapshot exceeded [`MAX_DIRECTOR_SNAPSHOT_BYTES`].
    #[error("tutorial snapshot byte length {bytes} exceeds limit {max}")]
    SnapshotTooLarge {
        /// Observed byte length.
        bytes: usize,
        /// Configured byte ceiling.
        max: usize,
    },
    /// Failed to serialize or deserialize a deterministic director snapshot.
    #[error("failed to serialize or restore tutorial snapshot: {0}")]
    Snapshot(#[from] serde_json::Error),
}

/// Headless adaptive tutorial director decoupled from rendering and audio backends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuidanceDirector {
    guidance_level: GuidanceLevel,
    current_lesson: Option<LessonId>,
    current_step_index: usize,
    hesitation_threshold_secs: u32,
    wrong_move_count: u32,
    mastery_streak: u32,
    completed_lessons: Vec<LessonId>,
    rewind_offered: bool,
    curriculum: TutorialCurriculum,
}

impl GuidanceDirector {
    /// Creates a new director loaded with the default five-lesson Herta Space Station curriculum.
    #[must_use]
    pub fn new(level: GuidanceLevel) -> Self {
        Self::with_curriculum(level, TutorialCurriculum::default_hss_curriculum())
    }

    /// Creates a new director backed by a custom [`TutorialCurriculum`].
    #[must_use]
    pub fn with_curriculum(level: GuidanceLevel, curriculum: TutorialCurriculum) -> Self {
        Self {
            guidance_level: level,
            current_lesson: None,
            current_step_index: 0,
            hesitation_threshold_secs: DEFAULT_HESITATION_THRESHOLD_SECS,
            wrong_move_count: 0,
            mastery_streak: 0,
            completed_lessons: Vec::new(),
            rewind_offered: false,
            curriculum,
        }
    }

    /// Overrides the hesitation threshold (in seconds) used for `Hesitated` events.
    #[must_use]
    pub fn with_hesitation_threshold(mut self, threshold_secs: u32) -> Self {
        self.hesitation_threshold_secs = threshold_secs;
        self
    }

    /// Returns the active [`GuidanceLevel`].
    #[must_use]
    pub const fn guidance_level(&self) -> GuidanceLevel {
        self.guidance_level
    }

    /// Switches [`GuidanceLevel`] live mid-match without losing lesson progress.
    pub fn set_guidance_level(&mut self, level: GuidanceLevel) {
        self.guidance_level = level;
    }

    /// Returns the active lesson identifier, if one has been started.
    #[must_use]
    pub const fn current_lesson(&self) -> Option<LessonId> {
        self.current_lesson
    }

    /// Zero-based index of the active step within the current lesson.
    #[must_use]
    pub const fn current_step_index(&self) -> usize {
        self.current_step_index
    }

    /// Seconds of inactivity required before hesitation assistance triggers.
    #[must_use]
    pub const fn hesitation_threshold_secs(&self) -> u32 {
        self.hesitation_threshold_secs
    }

    /// Consecutive wrong actions recorded on the current step.
    #[must_use]
    pub const fn wrong_move_count(&self) -> u32 {
        self.wrong_move_count
    }

    /// Consecutive clean goal matches across steps.
    #[must_use]
    pub const fn mastery_streak(&self) -> u32 {
        self.mastery_streak
    }

    /// Ordered, deduplicated list of completed lessons.
    #[must_use]
    pub fn completed_lessons(&self) -> &[LessonId] {
        &self.completed_lessons
    }

    /// Whether a gentle safe rewind is currently being offered for the active step.
    #[must_use]
    pub const fn rewind_offered(&self) -> bool {
        self.rewind_offered
    }

    /// Returns the curriculum loaded into this director.
    #[must_use]
    pub const fn curriculum(&self) -> &TutorialCurriculum {
        &self.curriculum
    }

    /// Returns the active [`LessonSpec`], if any.
    #[must_use]
    pub fn active_lesson_spec(&self) -> Option<&LessonSpec> {
        let id = self.current_lesson?;
        self.curriculum.lesson(id)
    }

    /// Returns the active [`LessonStep`] when a lesson is in progress and not yet finished.
    #[must_use]
    pub fn current_step(&self) -> Option<&LessonStep> {
        let lesson = self.active_lesson_spec()?;
        lesson.steps.get(self.current_step_index)
    }

    /// Optionally recommends stepping down one guidance tier after a clean mastery streak.
    ///
    /// Never automatically changes `guidance_level` and never forces removal of
    /// [`GuidanceLevel::HandHeld`].
    #[must_use]
    pub const fn recommended_step_down(&self) -> Option<GuidanceLevel> {
        self.guidance_level
            .recommend_step_down(self.mastery_streak, DEFAULT_MASTERY_STREAK_THRESHOLD)
    }

    /// Starts (or restarts) the specified lesson at step 0.
    pub fn start_lesson(&mut self, id: LessonId) -> Result<(), DirectorError> {
        if self.curriculum.lesson(id).is_none() {
            return Err(DirectorError::UnknownLesson { lesson: id });
        }
        self.current_lesson = Some(id);
        self.current_step_index = 0;
        self.wrong_move_count = 0;
        self.rewind_offered = false;
        Ok(())
    }

    /// Evaluates the current prompt to display to `player` given authoritative `state`.
    #[must_use]
    pub fn current_prompt(
        &self,
        state: &GameState,
        player: PlayerId,
    ) -> Option<(HintTriggerReason, TutorialPrompt)> {
        if !state.players.contains_key(&player) {
            return None;
        }
        let step = self.current_step()?;

        match self.guidance_level {
            GuidanceLevel::HandHeld => {
                if self.rewind_offered && self.wrong_move_count > 0 {
                    Some((
                        HintTriggerReason::GentleRecovery,
                        step.prompt.clone().with_safe_rewind(true),
                    ))
                } else {
                    Some((
                        HintTriggerReason::ActiveLessonStep,
                        step.prompt.clone().with_safe_rewind(true),
                    ))
                }
            }
            GuidanceLevel::ContextualHints => {
                if self.rewind_offered && self.wrong_move_count > 0 {
                    Some((
                        HintTriggerReason::GentleRecovery,
                        step.prompt.clone().with_safe_rewind(true),
                    ))
                } else {
                    None
                }
            }
            GuidanceLevel::CoachOnDemand => {
                if self.wrong_move_count >= COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD {
                    Some((
                        HintTriggerReason::GentleRecovery,
                        step.prompt.clone().with_safe_rewind(true),
                    ))
                } else {
                    None
                }
            }
            GuidanceLevel::Experienced => None,
        }
    }

    /// Processes a player interaction event and returns any adaptive coaching prompt.
    pub fn on_player_event(
        &mut self,
        event: PlayerEvent,
    ) -> Option<(HintTriggerReason, TutorialPrompt)> {
        match event {
            PlayerEvent::MatchedGoal { step_id } => self.handle_matched_goal(&step_id),
            PlayerEvent::WrongAction {
                attempted_label,
                reason,
            } => self.handle_wrong_action(&attempted_label, &reason),
            PlayerEvent::Hesitated { elapsed_secs } => self.handle_hesitation(elapsed_secs),
            PlayerEvent::AskedForHint => self.handle_asked_for_hint(),
            PlayerEvent::RequestedRewind => self.handle_requested_rewind(),
        }
    }

    /// Returns `true` when the currently active lesson has completed all of its steps.
    #[must_use]
    pub fn is_lesson_complete(&self) -> bool {
        let Some(lesson) = self.active_lesson_spec() else {
            return false;
        };
        self.current_step_index >= lesson.steps.len()
    }

    /// Returns `true` when every lesson in the curriculum has been completed at least once.
    #[must_use]
    pub fn is_curriculum_complete(&self) -> bool {
        !self.curriculum.is_empty()
            && self
                .curriculum
                .lessons()
                .iter()
                .all(|lesson| self.completed_lessons.contains(&lesson.id))
    }

    /// Serializes the director state into a deterministic JSON snapshot.
    pub fn to_snapshot_json(&self) -> Result<String, DirectorError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Restores a director state from JSON produced by [`Self::to_snapshot_json`].
    pub fn from_snapshot_json(json: &str) -> Result<Self, DirectorError> {
        if json.len() > MAX_DIRECTOR_SNAPSHOT_BYTES {
            return Err(DirectorError::SnapshotTooLarge {
                bytes: json.len(),
                max: MAX_DIRECTOR_SNAPSHOT_BYTES,
            });
        }
        let mut director: Self = serde_json::from_str(json)?;
        if let Some(lesson_id) = director.current_lesson
            && director.curriculum.lesson(lesson_id).is_none()
        {
            return Err(DirectorError::UnknownLesson { lesson: lesson_id });
        }
        let mut dedup = Vec::with_capacity(director.completed_lessons.len());
        for lesson_id in director.completed_lessons {
            if !dedup.contains(&lesson_id) {
                dedup.push(lesson_id);
            }
        }
        director.completed_lessons = dedup;
        Ok(director)
    }

    fn handle_matched_goal(
        &mut self,
        step_id: &str,
    ) -> Option<(HintTriggerReason, TutorialPrompt)> {
        let lesson_id = self.current_lesson?;
        let lesson = self.curriculum.lesson(lesson_id)?;
        let active_step = lesson.steps.get(self.current_step_index)?;
        if active_step.step_id != step_id {
            return None;
        }

        self.wrong_move_count = 0;
        self.rewind_offered = false;
        self.mastery_streak = self.mastery_streak.saturating_add(1);
        self.current_step_index = self.current_step_index.saturating_add(1);

        if self.current_step_index >= lesson.steps.len() {
            if !self.completed_lessons.contains(&lesson_id) {
                self.completed_lessons.push(lesson_id);
            }
            return None;
        }

        if self.guidance_level.shows_active_step_automatically() {
            let next_step = lesson.steps.get(self.current_step_index)?;
            return Some((
                HintTriggerReason::ActiveLessonStep,
                next_step.prompt.clone().with_safe_rewind(true),
            ));
        }

        None
    }

    fn handle_wrong_action(
        &mut self,
        attempted_label: &str,
        reason: &str,
    ) -> Option<(HintTriggerReason, TutorialPrompt)> {
        let step = self.current_step()?.clone();
        self.mastery_streak = 0;
        self.wrong_move_count = self.wrong_move_count.saturating_add(1);

        let should_surface = match self.guidance_level {
            GuidanceLevel::HandHeld | GuidanceLevel::ContextualHints => true,
            GuidanceLevel::CoachOnDemand => {
                self.wrong_move_count >= COACH_ON_DEMAND_WRONG_MOVE_THRESHOLD
            }
            GuidanceLevel::Experienced => false,
        };

        if !should_surface {
            return None;
        }

        self.rewind_offered = true;
        let prompt = step
            .prompt
            .for_gentle_recovery(attempted_label, reason, &step.recovery_hint);
        Some((HintTriggerReason::GentleRecovery, prompt))
    }

    fn handle_hesitation(
        &mut self,
        elapsed_secs: u32,
    ) -> Option<(HintTriggerReason, TutorialPrompt)> {
        if elapsed_secs < self.hesitation_threshold_secs {
            return None;
        }
        let step = self.current_step()?;
        match self.guidance_level {
            GuidanceLevel::HandHeld | GuidanceLevel::ContextualHints => Some((
                HintTriggerReason::HesitationAssist,
                step.prompt.clone().with_safe_rewind(true),
            )),
            GuidanceLevel::CoachOnDemand | GuidanceLevel::Experienced => None,
        }
    }

    fn handle_asked_for_hint(&mut self) -> Option<(HintTriggerReason, TutorialPrompt)> {
        let step = self.current_step()?;
        let allow_rewind = self.rewind_offered || self.guidance_level != GuidanceLevel::Experienced;
        Some((
            HintTriggerReason::PlayerRequestedCoach,
            step.prompt.clone().with_safe_rewind(allow_rewind),
        ))
    }

    fn handle_requested_rewind(&mut self) -> Option<(HintTriggerReason, TutorialPrompt)> {
        self.rewind_offered = false;
        self.wrong_move_count = 0;
        let step = self.current_step()?;
        if matches!(
            self.guidance_level,
            GuidanceLevel::HandHeld | GuidanceLevel::ContextualHints
        ) {
            return Some((
                HintTriggerReason::ActiveLessonStep,
                step.prompt.clone().with_safe_rewind(true),
            ));
        }
        None
    }
}
