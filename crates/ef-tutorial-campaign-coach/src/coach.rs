//! Deterministic coaching session engine with step validation, unlimited
//! zero-punishment undo checkpoints, adaptive hint escalation, and mastery tracking.

use std::collections::{BTreeMap, BTreeSet};

use ef_interactive_duel::{DEFAULT_SESSION_SEED, InteractiveSession, PlayMode};
use ef_mtg_tutorial::{
    GuidanceDirector, GuidanceLevel as TutorialGuidanceLevel, HintTriggerReason, PlayerEvent,
};
use ef_playable_shell::{SaveProfileV1, SaveSlotStore, fnv1a_64_digest};
use ef_story_campaign_ux::{GuidanceLevel as StoryGuidanceLevel, GuidanceState, SafeUndoOffer};
use serde::{Deserialize, Serialize};

use crate::error::TutorialCoachError;
use crate::lessons::{
    AdaptiveHint, CoachLesson, CoachLessonKind, CoachStep, HintTier, canonical_coach_lessons,
    ordered_tutorial_curriculum,
};

/// Mastery classification earned for an individual lesson.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum MasteryTier {
    /// Lesson has not yet been started.
    #[default]
    Unstarted,
    /// Lesson is currently in progress.
    InProgress,
    /// Lesson completed with demonstrations or heavy hint assistance.
    Guided,
    /// Lesson completed independently with some hints or recoveries.
    Proficient,
    /// Lesson completed cleanly with zero hints, zero demonstrations, and zero misses.
    Mastered,
}

impl MasteryTier {
    /// Human-readable label for progress cards.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unstarted => "Unstarted",
            Self::InProgress => "In Progress",
            Self::Guided => "Guided",
            Self::Proficient => "Proficient",
            Self::Mastered => "Mastered",
        }
    }
}

/// Non-punitive completion and mastery metrics tracked for a single lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonMastery {
    /// Lesson identifier.
    pub lesson: CoachLessonKind,
    /// Whether the lesson has been started at least once.
    pub started: bool,
    /// Whether every step in the lesson has been completed.
    pub completed: bool,
    /// Number of steps cleared so far.
    pub steps_completed: usize,
    /// Total number of steps in the lesson.
    pub total_steps: usize,
    /// Steps completed directly by the player (not auto-demonstrated).
    pub independent_steps: usize,
    /// Steps completed via [`TutorialCoachSession::auto_demonstrate_step`].
    pub demonstrated_steps: usize,
    /// Total hints requested or surfaced via escalation.
    pub hints_used: u32,
    /// Total recoverable invalid/off-goal attempts on this lesson.
    pub invalid_attempts: u32,
    /// Total zero-punishment undo restores executed while on this lesson.
    pub undos_performed: u32,
    /// Highest adaptive hint tier reached during this lesson.
    pub highest_hint_tier: HintTier,
    /// Non-punitive mastery score (`0..=100`).
    pub mastery_score_pct: u8,
    /// Derived mastery tier classification.
    pub tier: MasteryTier,
}

impl LessonMastery {
    fn new(lesson: CoachLessonKind, total_steps: usize) -> Self {
        Self {
            lesson,
            started: false,
            completed: false,
            steps_completed: 0,
            total_steps,
            independent_steps: 0,
            demonstrated_steps: 0,
            hints_used: 0,
            invalid_attempts: 0,
            undos_performed: 0,
            highest_hint_tier: HintTier::Nudge,
            mastery_score_pct: 0,
            tier: MasteryTier::Unstarted,
        }
    }

    fn recompute(&mut self) {
        if self.total_steps == 0 {
            self.mastery_score_pct = 100;
            self.tier = MasteryTier::Mastered;
            return;
        }
        if !self.started {
            self.mastery_score_pct = 0;
            self.tier = MasteryTier::Unstarted;
            return;
        }
        if !self.completed {
            let pct = (self.steps_completed.saturating_mul(60)) / self.total_steps;
            self.mastery_score_pct = pct.min(60) as u8;
            self.tier = MasteryTier::InProgress;
            return;
        }

        // Non-punitive mastery formula: completing every step guarantees at least 70%.
        // Undos carry zero penalty!
        let independence_bonus =
            ((self.independent_steps.saturating_mul(30)) / self.total_steps) as u8;
        let hint_adjustment = self.hints_used.min(10) as u8;
        let raw = 70u8
            .saturating_add(independence_bonus)
            .saturating_sub(hint_adjustment);
        self.mastery_score_pct = raw.clamp(70, 100);

        self.tier =
            if self.demonstrated_steps == 0 && self.hints_used == 0 && self.invalid_attempts == 0 {
                MasteryTier::Mastered
            } else if self.demonstrated_steps == 0 {
                MasteryTier::Proficient
            } else {
                MasteryTier::Guided
            };
    }
}

/// Aggregated mastery summary across all 5 progressive lessons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachMasterySummary {
    /// Completed lesson count.
    pub lessons_completed: usize,
    /// Total lessons in the curriculum (`5`).
    pub total_lessons: usize,
    /// Whether all 5 lessons have been completed.
    pub all_lessons_complete: bool,
    /// Average mastery score percentage across all 5 lessons (`0..=100`).
    pub overall_mastery_pct: u8,
    /// Total steps completed independently across all lessons.
    pub total_independent_steps: usize,
    /// Total steps completed via auto-demonstration across all lessons.
    pub total_demonstrated_steps: usize,
    /// Total hints surfaced across all lessons.
    pub total_hints_used: u32,
    /// Total recoverable invalid step attempts across all lessons.
    pub total_invalid_attempts: u32,
    /// Total zero-punishment undo restores performed across the session.
    pub total_undos_performed: u32,
    /// Optional gentle step-down recommendation from `ef-mtg-tutorial::GuidanceDirector`.
    pub recommended_guidance_level: Option<TutorialGuidanceLevel>,
    /// Per-lesson mastery breakdowns in canonical progression order.
    pub per_lesson: Vec<LessonMastery>,
}

/// Result returned by [`TutorialCoachSession::submit_action`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum StepEvaluation {
    /// Player executed the expected action and advanced cleanly.
    StepAdvanced {
        /// Lesson containing the completed step.
        lesson: CoachLessonKind,
        /// Completed step identifier.
        completed_step_id: String,
        /// Applied action identifier.
        action_id: String,
        /// Whether this step completed the entire lesson.
        lesson_complete: bool,
        /// Next active step identifier, if any remains in this lesson.
        next_step_id: Option<String>,
        /// Next active hint tier (reset to `Nudge` for the new step).
        next_hint_tier: HintTier,
        /// Checkpoint ID recorded before advancing (available for unlimited undo).
        checkpoint_id: u64,
        /// Deterministic state digest after advancing.
        state_digest: u64,
    },
    /// Player attempted an off-goal or invalid action; recovered gently with zero punishment.
    InvalidActionRecovered {
        /// Active lesson kind.
        lesson: CoachLessonKind,
        /// Active step identifier that remains ready for retry.
        active_step_id: String,
        /// Action identifier attempted by the player.
        attempted_action_id: String,
        /// Plain-language recovery message.
        recovery_message: String,
        /// Newly escalated adaptive hint.
        escalated_hint: AdaptiveHint,
        /// Safe undo offer generated by `ef-story-campaign-ux`.
        safe_undo_offer: Option<SafeUndoOffer>,
        /// Deterministic state digest (step remains unchanged).
        state_digest: u64,
    },
}

/// Outcome returned by [`TutorialCoachSession::auto_demonstrate_step`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoDemoOutcome {
    /// Lesson containing the demonstrated step.
    pub lesson: CoachLessonKind,
    /// Demonstrated step identifier.
    pub step_id: String,
    /// Executed canonical action identifier.
    pub executed_action_id: String,
    /// Explanation presented during demonstration.
    pub demonstration_message: String,
    /// Whether this demonstration completed the lesson.
    pub lesson_complete: bool,
    /// Checkpoint ID captured prior to demonstration so the player can undo and try it themselves.
    pub checkpoint_id: u64,
    /// Deterministic state digest after demonstration.
    pub state_digest: u64,
}

/// Outcome returned by zero-punishment undo operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoOutcome {
    /// Restored checkpoint identifier.
    pub restored_checkpoint_id: u64,
    /// Number of checkpoints popped.
    pub steps_rewound: usize,
    /// Active lesson after restore.
    pub active_lesson: Option<CoachLessonKind>,
    /// Active step index after restore.
    pub active_step_index: usize,
    /// Remaining checkpoints still available on the undo stack.
    pub remaining_checkpoints: usize,
    /// Deterministic state digest after restore (matches original checkpoint digest).
    pub restored_state_digest: u64,
}

/// Snapshot metadata exposed for UI undo history rails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckpointSummary {
    /// Monotonic checkpoint identifier.
    pub checkpoint_id: u64,
    /// Descriptive label explaining what state this checkpoint represents.
    pub label: String,
    /// Active lesson when captured.
    pub lesson: Option<CoachLessonKind>,
    /// Step index when captured.
    pub step_index: usize,
    /// Exact FNV-1a 64-bit state digest captured at this checkpoint.
    pub state_digest: u64,
}

#[derive(Debug, Clone)]
struct CoachCheckpoint {
    checkpoint_id: u64,
    label: String,
    state_digest: u64,
    active_lesson: Option<CoachLessonKind>,
    step_index: usize,
    current_hint_tier: HintTier,
    hint_surfaced_on_step: bool,
    consecutive_misses_on_step: u32,
    completed_lessons: BTreeSet<CoachLessonKind>,
    mastery: BTreeMap<CoachLessonKind, LessonMastery>,
    director: GuidanceDirector,
    story_guidance: GuidanceState,
    profile: SaveProfileV1,
    interactive: InteractiveSession,
}

/// Serializable representation of coach progress (for JSON export/import and verification).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoachSessionSnapshot {
    /// Deterministic session seed.
    pub seed: u64,
    /// Currently active lesson, if any.
    pub active_lesson: Option<CoachLessonKind>,
    /// Active step index within `active_lesson`.
    pub step_index: usize,
    /// Current hint escalation tier on the active step.
    pub current_hint_tier: HintTier,
    /// Whether at least one hint has already been surfaced on the current step.
    pub hint_surfaced_on_step: bool,
    /// Consecutive invalid attempts on the current step.
    pub consecutive_misses_on_step: u32,
    /// Completed lessons in deterministic order.
    pub completed_lessons: Vec<CoachLessonKind>,
    /// Active `ef-mtg-tutorial` guidance level.
    pub guidance_level: TutorialGuidanceLevel,
    /// Total zero-punishment undo restores performed.
    pub total_undos_performed: u32,
    /// Number of undo checkpoints currently retained.
    pub undo_checkpoint_count: usize,
    /// Replay log of actions applied to the bridged `InteractiveSession`.
    pub interactive_replay_actions: Vec<String>,
    /// Backing `SaveProfileV1` JSON bytes checksum.
    pub save_checksum_fnv1a64: u64,
    /// Per-lesson mastery records.
    pub mastery: Vec<LessonMastery>,
    /// Deterministic FNV-1a 64-bit digest covering the full session state.
    pub state_digest: u64,
}

/// Unified deterministic coaching session bridging `ef-mtg-tutorial`,
/// `ef-story-campaign-ux`, `ef-interactive-duel`, and `ef-playable-shell`.
#[derive(Debug, Clone)]
pub struct TutorialCoachSession {
    seed: u64,
    lessons: Vec<CoachLesson>,
    active_lesson: Option<CoachLessonKind>,
    step_index: usize,
    current_hint_tier: HintTier,
    hint_surfaced_on_step: bool,
    consecutive_misses_on_step: u32,
    completed_lessons: BTreeSet<CoachLessonKind>,
    mastery: BTreeMap<CoachLessonKind, LessonMastery>,
    director: GuidanceDirector,
    story_guidance: GuidanceState,
    profile: SaveProfileV1,
    save_store: SaveSlotStore,
    interactive: InteractiveSession,
    undo_stack: Vec<CoachCheckpoint>,
    next_checkpoint_id: u64,
    total_undos_performed: u32,
    last_hint_reason: Option<HintTriggerReason>,
}

impl TutorialCoachSession {
    /// Creates a new deterministic coaching session using [`DEFAULT_SESSION_SEED`].
    pub fn new_default() -> Result<Self, TutorialCoachError> {
        Self::new(DEFAULT_SESSION_SEED, TutorialGuidanceLevel::HandHeld)
    }

    /// Creates a new deterministic coaching session seeded with `seed` and `guidance_level`.
    pub fn new(
        seed: u64,
        guidance_level: TutorialGuidanceLevel,
    ) -> Result<Self, TutorialCoachError> {
        let lessons = canonical_coach_lessons();
        let mut mastery = BTreeMap::new();
        for lesson in &lessons {
            let _ = mastery.insert(
                lesson.kind,
                LessonMastery::new(lesson.kind, lesson.steps.len()),
            );
        }

        let curriculum = ordered_tutorial_curriculum();
        let director = GuidanceDirector::with_curriculum(guidance_level, curriculum);
        let story_guidance =
            GuidanceState::new(StoryGuidanceLevel::from_tutorial_level(guidance_level));
        let interactive = InteractiveSession::new(PlayMode::Tutorial, seed)?;
        let mut profile = interactive.save_snapshot();
        let mut save_store = SaveSlotStore::new();
        let _ = save_store.save_atomic(&mut profile)?;

        Ok(Self {
            seed,
            lessons,
            active_lesson: None,
            step_index: 0,
            current_hint_tier: HintTier::Nudge,
            hint_surfaced_on_step: false,
            consecutive_misses_on_step: 0,
            completed_lessons: BTreeSet::new(),
            mastery,
            director,
            story_guidance,
            profile,
            save_store,
            interactive,
            undo_stack: Vec::new(),
            next_checkpoint_id: 1,
            total_undos_performed: 0,
            last_hint_reason: None,
        })
    }

    /// Returns the deterministic seed used by this session.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Returns all 5 progressive lessons in canonical order.
    #[must_use]
    pub fn lessons(&self) -> &[CoachLesson] {
        &self.lessons
    }

    /// Returns the currently active lesson kind, if one has been started.
    #[must_use]
    pub const fn active_lesson(&self) -> Option<CoachLessonKind> {
        self.active_lesson
    }

    /// Zero-based index of the current step inside [`Self::active_lesson`].
    #[must_use]
    pub const fn current_step_index(&self) -> usize {
        self.step_index
    }

    /// Active hint escalation tier on the current step.
    #[must_use]
    pub const fn current_hint_tier(&self) -> HintTier {
        self.current_hint_tier
    }

    /// Current `ef-mtg-tutorial::GuidanceLevel`.
    #[must_use]
    pub const fn guidance_level(&self) -> TutorialGuidanceLevel {
        self.director.guidance_level()
    }

    /// Switches guidance level live across both `ef-mtg-tutorial` and `ef-story-campaign-ux`.
    pub fn set_guidance_level(&mut self, level: TutorialGuidanceLevel) {
        self.director.set_guidance_level(level);
        self.story_guidance
            .set_level(StoryGuidanceLevel::from_tutorial_level(level));
        self.interactive
            .toggle_tutorial_guidance(level != TutorialGuidanceLevel::Experienced);
    }

    /// Most recent `ef-mtg-tutorial::HintTriggerReason`, if any hint has fired.
    #[must_use]
    pub const fn last_hint_reason(&self) -> Option<HintTriggerReason> {
        self.last_hint_reason
    }

    /// Read-only access to the bridged `ef-mtg-tutorial::GuidanceDirector`.
    #[must_use]
    pub const fn director(&self) -> &GuidanceDirector {
        &self.director
    }

    /// Read-only access to the bridged `ef-story-campaign-ux::GuidanceState`.
    #[must_use]
    pub const fn story_guidance(&self) -> &GuidanceState {
        &self.story_guidance
    }

    /// Read-only access to the bridged `ef-interactive-duel::InteractiveSession`.
    #[must_use]
    pub const fn interactive_session(&self) -> &InteractiveSession {
        &self.interactive
    }

    /// Read-only access to the backing `ef-playable-shell::SaveProfileV1`.
    #[must_use]
    pub const fn profile(&self) -> &SaveProfileV1 {
        &self.profile
    }

    /// Returns the active [`CoachLesson`] specification, if any.
    #[must_use]
    pub fn active_lesson_spec(&self) -> Option<&CoachLesson> {
        let kind = self.active_lesson?;
        self.lessons.iter().find(|l| l.kind == kind)
    }

    /// Returns the active [`CoachStep`], if a lesson is in progress and not yet completed.
    #[must_use]
    pub fn current_step(&self) -> Option<&CoachStep> {
        let lesson = self.active_lesson_spec()?;
        lesson.steps.get(self.step_index)
    }

    /// Returns whether `lesson` has been completed.
    #[must_use]
    pub fn is_lesson_complete(&self, lesson: CoachLessonKind) -> bool {
        self.completed_lessons.contains(&lesson)
    }

    /// Returns whether all 5 progressive lessons have been completed.
    #[must_use]
    pub fn all_lessons_complete(&self) -> bool {
        CoachLessonKind::ALL
            .iter()
            .all(|kind| self.completed_lessons.contains(kind))
    }

    /// Returns the number of undo checkpoints currently retained.
    #[must_use]
    pub fn undo_checkpoint_count(&self) -> usize {
        self.undo_stack.len()
    }

    /// Total zero-punishment undo restores performed in this session.
    #[must_use]
    pub const fn total_undos_performed(&self) -> u32 {
        self.total_undos_performed
    }

    /// Returns summaries of all retained undo checkpoints (oldest first).
    #[must_use]
    pub fn checkpoint_summaries(&self) -> Vec<CheckpointSummary> {
        self.undo_stack
            .iter()
            .map(|cp| CheckpointSummary {
                checkpoint_id: cp.checkpoint_id,
                label: cp.label.clone(),
                lesson: cp.active_lesson,
                step_index: cp.step_index,
                state_digest: cp.state_digest,
            })
            .collect()
    }

    /// Starts (or restarts) a progressive lesson by its slug.
    pub fn start_lesson_by_slug(&mut self, slug: &str) -> Result<u64, TutorialCoachError> {
        let kind =
            CoachLessonKind::from_slug(slug).ok_or_else(|| TutorialCoachError::UnknownLesson {
                lesson_id: slug.to_owned(),
            })?;
        self.start_lesson(kind)
    }

    /// Starts (or restarts) `kind` at step `0`, saving an undo checkpoint before switching.
    pub fn start_lesson(&mut self, kind: CoachLessonKind) -> Result<u64, TutorialCoachError> {
        let lesson = self
            .lessons
            .iter()
            .find(|l| l.kind == kind)
            .cloned()
            .ok_or_else(|| TutorialCoachError::UnknownLesson {
                lesson_id: kind.slug().to_owned(),
            })?;
        let cp_id = self.push_checkpoint(format!("before_start:{}", kind.slug()));
        if let Err(err) = self.director.start_lesson(kind.tutorial_lesson_id()) {
            let _ = self.undo_stack.pop();
            return Err(err.into());
        }
        self.active_lesson = Some(kind);
        self.step_index = 0;
        self.current_hint_tier = HintTier::Nudge;
        self.hint_surfaced_on_step = false;
        self.consecutive_misses_on_step = 0;
        if let Some(entry) = self.mastery.get_mut(&kind) {
            entry.started = true;
            entry.recompute();
        }
        let _ = self.story_guidance.emit_step_tip(
            lesson.title.clone(),
            format!("Starting {}", lesson.title),
            lesson.focus_summary.clone(),
            lesson
                .steps
                .first()
                .map_or("CR 100.1", |s| s.cr_reference.as_str()),
            Vec::new(),
        );
        Ok(cp_id)
    }

    /// Explicitly captures a named zero-punishment undo checkpoint of the exact current state.
    pub fn create_checkpoint(&mut self, label: impl Into<String>) -> u64 {
        self.push_checkpoint(label.into())
    }

    /// Validates a player action against the active step.
    ///
    /// Correct actions advance the step (after saving an undo checkpoint so the player can
    /// always rewind with zero penalty). Off-goal actions never punish the player: they
    /// emit gentle recovery guidance, a `SafeUndoOffer`, and escalate the adaptive hint tier
    /// (`Nudge -> Highlight -> Explain -> AutoDemonstrate`).
    pub fn submit_action(&mut self, action_id: &str) -> Result<StepEvaluation, TutorialCoachError> {
        let trimmed = action_id.trim();
        if trimmed.is_empty() {
            return Err(TutorialCoachError::EmptyActionId);
        }
        let lesson_kind = self
            .active_lesson
            .ok_or(TutorialCoachError::NoActiveLesson)?;
        let step =
            self.current_step()
                .cloned()
                .ok_or(TutorialCoachError::LessonAlreadyComplete {
                    lesson: lesson_kind,
                })?;

        if trimmed == step.expected_action_id {
            let checkpoint_id = self.push_checkpoint(format!(
                "before_step:{}:{}",
                lesson_kind.slug(),
                self.step_index
            ));
            self.advance_step_internal(lesson_kind, &step, false)?;
            let lesson_complete = self.current_step().is_none();
            let next_step_id = self.current_step().map(|s| s.step_id.clone());
            Ok(StepEvaluation::StepAdvanced {
                lesson: lesson_kind,
                completed_step_id: step.step_id,
                action_id: trimmed.to_owned(),
                lesson_complete,
                next_step_id,
                next_hint_tier: self.current_hint_tier,
                checkpoint_id,
                state_digest: self.state_digest(),
            })
        } else {
            self.consecutive_misses_on_step = self.consecutive_misses_on_step.saturating_add(1);
            let reason = format!(
                "\"{trimmed}\" does not match the goal for this step ({}).",
                step.suggested_action_label
            );
            let _ = self.director.on_player_event(PlayerEvent::WrongAction {
                attempted_label: trimmed.to_owned(),
                reason: reason.clone(),
            });
            self.last_hint_reason = Some(HintTriggerReason::GentleRecovery);

            let safe_undo_offer = self.story_guidance.evaluate_safe_undo(
                lesson_kind.default_undo_reason(),
                &reason,
                self.interactive.turn_number(),
                step.suggested_action_label.clone(),
            );

            let escalated_hint = self.escalate_hint_internal(lesson_kind, &step, true);
            if let Some(entry) = self.mastery.get_mut(&lesson_kind) {
                entry.invalid_attempts = entry.invalid_attempts.saturating_add(1);
                entry.recompute();
            }

            Ok(StepEvaluation::InvalidActionRecovered {
                lesson: lesson_kind,
                active_step_id: step.step_id,
                attempted_action_id: trimmed.to_owned(),
                recovery_message: format!("No worries — {} {}", step.recovery_hint, reason),
                escalated_hint,
                safe_undo_offer,
                state_digest: self.state_digest(),
            })
        }
    }

    /// Requests an adaptive hint for the active step, escalating
    /// `Nudge -> Highlight -> Explain -> AutoDemonstrate`.
    pub fn request_hint(&mut self) -> Result<AdaptiveHint, TutorialCoachError> {
        let lesson_kind = self
            .active_lesson
            .ok_or(TutorialCoachError::NoActiveLesson)?;
        let step =
            self.current_step()
                .cloned()
                .ok_or(TutorialCoachError::LessonAlreadyComplete {
                    lesson: lesson_kind,
                })?;
        let _ = self.director.on_player_event(PlayerEvent::AskedForHint);
        self.last_hint_reason = Some(HintTriggerReason::PlayerRequestedCoach);
        let should_escalate = self.hint_surfaced_on_step;
        Ok(self.escalate_hint_internal(lesson_kind, &step, should_escalate))
    }

    /// Reports player hesitation in seconds, escalating the hint ladder when
    /// `elapsed_secs >= director.hesitation_threshold_secs()`.
    pub fn report_hesitation(
        &mut self,
        elapsed_secs: u32,
    ) -> Result<Option<AdaptiveHint>, TutorialCoachError> {
        let lesson_kind = self
            .active_lesson
            .ok_or(TutorialCoachError::NoActiveLesson)?;
        let step =
            self.current_step()
                .cloned()
                .ok_or(TutorialCoachError::LessonAlreadyComplete {
                    lesson: lesson_kind,
                })?;
        let prompted = self
            .director
            .on_player_event(PlayerEvent::Hesitated { elapsed_secs });
        if prompted.is_some() || elapsed_secs >= self.director.hesitation_threshold_secs() {
            self.last_hint_reason = Some(HintTriggerReason::HesitationAssist);
            let should_escalate = self.hint_surfaced_on_step;
            return Ok(Some(self.escalate_hint_internal(
                lesson_kind,
                &step,
                should_escalate,
            )));
        }
        Ok(None)
    }

    /// Auto-demonstrates the current step with zero punishment, capturing an undo checkpoint
    /// beforehand so the player can rewind and try the action independently at any time.
    pub fn auto_demonstrate_step(&mut self) -> Result<AutoDemoOutcome, TutorialCoachError> {
        let lesson_kind = self
            .active_lesson
            .ok_or(TutorialCoachError::NoActiveLesson)?;
        let step =
            self.current_step()
                .cloned()
                .ok_or(TutorialCoachError::LessonAlreadyComplete {
                    lesson: lesson_kind,
                })?;
        let checkpoint_id = self.push_checkpoint(format!(
            "before_demo:{}:{}",
            lesson_kind.slug(),
            self.step_index
        ));
        self.current_hint_tier = HintTier::AutoDemonstrate;
        self.hint_surfaced_on_step = true;
        if let Some(entry) = self.mastery.get_mut(&lesson_kind) {
            entry.highest_hint_tier = HintTier::AutoDemonstrate;
            entry.hints_used = entry.hints_used.saturating_add(1);
        }
        let demonstration_message = step.hints.auto_demonstrate.clone();
        self.advance_step_internal(lesson_kind, &step, true)?;
        let lesson_complete = self.current_step().is_none();

        Ok(AutoDemoOutcome {
            lesson: lesson_kind,
            step_id: step.step_id,
            executed_action_id: step.expected_action_id,
            demonstration_message,
            lesson_complete,
            checkpoint_id,
            state_digest: self.state_digest(),
        })
    }

    /// Restores the most recent undo checkpoint with zero punishment.
    ///
    /// Preserves monotonic undo telemetry (`total_undos_performed`, per-lesson `undos_performed`)
    /// so coaching reports can track helpful rewinds while guaranteeing exact restoration parity
    /// for all lesson/step/hint/profile/interactive state.
    pub fn undo(&mut self) -> Result<UndoOutcome, TutorialCoachError> {
        self.undo_steps(1)
    }

    /// Rewinds `steps` checkpoints back on the unlimited undo stack with zero punishment.
    pub fn undo_steps(&mut self, steps: usize) -> Result<UndoOutcome, TutorialCoachError> {
        if steps == 0 {
            return Err(TutorialCoachError::NoUndoCheckpoint);
        }
        if self.undo_stack.len() < steps {
            return Err(TutorialCoachError::NoUndoCheckpoint);
        }
        let target_idx = self.undo_stack.len() - steps;
        let checkpoint = self.undo_stack.remove(target_idx);
        self.undo_stack.truncate(target_idx);
        Ok(self.restore_checkpoint(checkpoint, steps))
    }

    /// Restores a specific checkpoint by ID, discarding any checkpoints newer than it.
    pub fn undo_to_checkpoint(
        &mut self,
        checkpoint_id: u64,
    ) -> Result<UndoOutcome, TutorialCoachError> {
        let Some(pos) = self
            .undo_stack
            .iter()
            .position(|cp| cp.checkpoint_id == checkpoint_id)
        else {
            return Err(TutorialCoachError::InvalidCheckpointId { checkpoint_id });
        };
        let steps_rewound = self.undo_stack.len() - pos;
        let checkpoint = self.undo_stack.remove(pos);
        self.undo_stack.truncate(pos);
        Ok(self.restore_checkpoint(checkpoint, steps_rewound))
    }

    /// Returns a complete, non-punitive mastery summary across all 5 progressive lessons.
    #[must_use]
    pub fn mastery_summary(&self) -> CoachMasterySummary {
        let per_lesson: Vec<LessonMastery> = CoachLessonKind::ALL
            .into_iter()
            .filter_map(|kind| self.mastery.get(&kind).cloned())
            .collect();
        let total_lessons = per_lesson.len();
        let lessons_completed = per_lesson.iter().filter(|m| m.completed).count();
        let score_sum: u32 = per_lesson
            .iter()
            .map(|m| u32::from(m.mastery_score_pct))
            .fold(0_u32, u32::saturating_add);
        let overall_mastery_pct = if total_lessons == 0 {
            0
        } else {
            (score_sum / (total_lessons as u32)) as u8
        };
        let total_independent_steps = per_lesson
            .iter()
            .map(|m| m.independent_steps)
            .fold(0_usize, usize::saturating_add);
        let total_demonstrated_steps = per_lesson
            .iter()
            .map(|m| m.demonstrated_steps)
            .fold(0_usize, usize::saturating_add);
        let total_hints_used = per_lesson
            .iter()
            .map(|m| m.hints_used)
            .fold(0_u32, u32::saturating_add);
        let total_invalid_attempts = per_lesson
            .iter()
            .map(|m| m.invalid_attempts)
            .fold(0_u32, u32::saturating_add);

        CoachMasterySummary {
            lessons_completed,
            total_lessons,
            all_lessons_complete: lessons_completed == total_lessons && total_lessons > 0,
            overall_mastery_pct,
            total_independent_steps,
            total_demonstrated_steps,
            total_hints_used,
            total_invalid_attempts,
            total_undos_performed: self.total_undos_performed,
            recommended_guidance_level: self.director.recommended_step_down(),
            per_lesson,
        }
    }

    /// Atomically commits and verifies the backing `SaveProfileV1` via `ef-playable-shell`.
    pub fn sync_profile_save(&mut self) -> Result<u64, TutorialCoachError> {
        self.profile.tutorial.completed_lesson_ids = self
            .completed_lessons
            .iter()
            .map(|k| k.slug().to_owned())
            .collect();
        self.profile.tutorial.onboarding_complete = self.all_lessons_complete();
        self.profile.tutorial.hand_held_completed = self.all_lessons_complete();
        let checksum = self.save_store.save_atomic(&mut self.profile)?;
        let encoded = self.profile.encode_bytes()?;
        let verified = SaveProfileV1::decode_and_verify(&encoded)?;
        self.profile = verified;
        Ok(checksum)
    }

    /// Computes a deterministic FNV-1a 64-bit digest covering all restorable coach state.
    ///
    /// Note: `total_undos_performed` and per-lesson `undos_performed` are intentionally excluded
    /// so restoring a checkpoint guarantees bit-exact [`Self::state_digest`] parity with the
    /// checkpoint's captured digest.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(256);
        buf.extend_from_slice(&self.seed.to_le_bytes());
        match self.active_lesson {
            Some(kind) => {
                buf.push(1);
                buf.extend_from_slice(kind.slug().as_bytes());
            }
            None => buf.push(0),
        }
        buf.extend_from_slice(&(self.step_index as u64).to_le_bytes());
        buf.push(self.current_hint_tier.ordinal());
        buf.push(u8::from(self.hint_surfaced_on_step));
        buf.extend_from_slice(&self.consecutive_misses_on_step.to_le_bytes());
        buf.extend_from_slice(self.director.guidance_level().label().as_bytes());
        for kind in &self.completed_lessons {
            buf.extend_from_slice(kind.slug().as_bytes());
        }
        for (kind, m) in &self.mastery {
            buf.extend_from_slice(kind.slug().as_bytes());
            buf.push(u8::from(m.started));
            buf.push(u8::from(m.completed));
            buf.extend_from_slice(&(m.steps_completed as u64).to_le_bytes());
            buf.extend_from_slice(&(m.independent_steps as u64).to_le_bytes());
            buf.extend_from_slice(&(m.demonstrated_steps as u64).to_le_bytes());
            buf.extend_from_slice(&m.hints_used.to_le_bytes());
            buf.extend_from_slice(&m.invalid_attempts.to_le_bytes());
            buf.push(m.highest_hint_tier.ordinal());
            buf.push(m.mastery_score_pct);
        }
        buf.extend_from_slice(&self.interactive.state_digest().to_le_bytes());
        buf.extend_from_slice(
            &(self.profile.tutorial.completed_lesson_ids.len() as u64).to_le_bytes(),
        );
        buf.push(u8::from(self.profile.tutorial.onboarding_complete));
        fnv1a_64_digest(&buf)
    }

    /// Exports a serializable snapshot of the current coaching session.
    #[must_use]
    pub fn snapshot(&self) -> CoachSessionSnapshot {
        let mastery = CoachLessonKind::ALL
            .into_iter()
            .filter_map(|k| self.mastery.get(&k).cloned())
            .collect();
        let interactive_replay_actions = self
            .interactive
            .replay_log()
            .iter()
            .map(|e| e.action_id.clone())
            .collect();
        let save_checksum_fnv1a64 = self.profile.compute_checksum().unwrap_or(0);
        CoachSessionSnapshot {
            seed: self.seed,
            active_lesson: self.active_lesson,
            step_index: self.step_index,
            current_hint_tier: self.current_hint_tier,
            hint_surfaced_on_step: self.hint_surfaced_on_step,
            consecutive_misses_on_step: self.consecutive_misses_on_step,
            completed_lessons: self.completed_lessons.iter().copied().collect(),
            guidance_level: self.director.guidance_level(),
            total_undos_performed: self.total_undos_performed,
            undo_checkpoint_count: self.undo_stack.len(),
            interactive_replay_actions,
            save_checksum_fnv1a64,
            mastery,
            state_digest: self.state_digest(),
        }
    }

    /// Serializes [`Self::snapshot`] as pretty JSON.
    pub fn snapshot_json(&self) -> Result<String, TutorialCoachError> {
        Ok(serde_json::to_string_pretty(&self.snapshot())?)
    }

    fn push_checkpoint(&mut self, label: String) -> u64 {
        let checkpoint_id = self.next_checkpoint_id;
        self.next_checkpoint_id = self.next_checkpoint_id.saturating_add(1);
        let state_digest = self.state_digest();
        self.undo_stack.push(CoachCheckpoint {
            checkpoint_id,
            label,
            state_digest,
            active_lesson: self.active_lesson,
            step_index: self.step_index,
            current_hint_tier: self.current_hint_tier,
            hint_surfaced_on_step: self.hint_surfaced_on_step,
            consecutive_misses_on_step: self.consecutive_misses_on_step,
            completed_lessons: self.completed_lessons.clone(),
            mastery: self.mastery.clone(),
            director: self.director.clone(),
            story_guidance: self.story_guidance.clone(),
            profile: self.profile.clone(),
            interactive: self.interactive.clone(),
        });
        checkpoint_id
    }

    fn restore_checkpoint(
        &mut self,
        checkpoint: CoachCheckpoint,
        steps_rewound: usize,
    ) -> UndoOutcome {
        let restored_checkpoint_id = checkpoint.checkpoint_id;
        let prev_undos: BTreeMap<CoachLessonKind, u32> = self
            .mastery
            .iter()
            .map(|(k, m)| (*k, m.undos_performed))
            .collect();
        let active_for_telemetry = checkpoint.active_lesson.or(self.active_lesson);

        self.active_lesson = checkpoint.active_lesson;
        self.step_index = checkpoint.step_index;
        self.current_hint_tier = checkpoint.current_hint_tier;
        self.hint_surfaced_on_step = checkpoint.hint_surfaced_on_step;
        self.consecutive_misses_on_step = checkpoint.consecutive_misses_on_step;
        self.completed_lessons = checkpoint.completed_lessons;
        self.mastery = checkpoint.mastery;
        self.director = checkpoint.director;
        self.story_guidance = checkpoint.story_guidance;
        self.profile = checkpoint.profile;
        self.interactive = checkpoint.interactive;

        // Keep monotonic non-punitive undo counts for telemetry without altering state_digest.
        for (k, count) in prev_undos {
            if let Some(m) = self.mastery.get_mut(&k) {
                m.undos_performed = count;
            }
        }
        self.total_undos_performed = self.total_undos_performed.saturating_add(1);
        if let Some(kind) = active_for_telemetry
            && let Some(m) = self.mastery.get_mut(&kind)
        {
            m.undos_performed = m.undos_performed.saturating_add(1);
        }
        let _ = self.director.on_player_event(PlayerEvent::RequestedRewind);

        UndoOutcome {
            restored_checkpoint_id,
            steps_rewound,
            active_lesson: self.active_lesson,
            active_step_index: self.step_index,
            remaining_checkpoints: self.undo_stack.len(),
            restored_state_digest: self.state_digest(),
        }
    }

    fn escalate_hint_internal(
        &mut self,
        lesson_kind: CoachLessonKind,
        step: &CoachStep,
        escalate_tier: bool,
    ) -> AdaptiveHint {
        if escalate_tier {
            self.current_hint_tier = self.current_hint_tier.escalate();
        }
        self.hint_surfaced_on_step = true;
        let tier = self.current_hint_tier;
        if let Some(entry) = self.mastery.get_mut(&lesson_kind) {
            entry.hints_used = entry.hints_used.saturating_add(1);
            if tier > entry.highest_hint_tier {
                entry.highest_hint_tier = tier;
            }
            entry.recompute();
        }
        AdaptiveHint {
            lesson: lesson_kind,
            step_index: self.step_index,
            step_id: step.step_id.clone(),
            tier,
            message: step.hints.text_for(tier).to_owned(),
            highlight_target: (tier >= HintTier::Highlight).then_some(step.highlight_target),
            auto_demo_action_id: (tier == HintTier::AutoDemonstrate)
                .then(|| step.expected_action_id.clone()),
            cr_reference: step.cr_reference.clone(),
            undo_available: !self.undo_stack.is_empty(),
        }
    }

    fn advance_step_internal(
        &mut self,
        lesson_kind: CoachLessonKind,
        step: &CoachStep,
        was_demonstrated: bool,
    ) -> Result<(), TutorialCoachError> {
        let _ = self.director.on_player_event(PlayerEvent::MatchedGoal {
            step_id: step.step_id.clone(),
        });
        let _ = self.story_guidance.emit_step_tip(
            step.suggested_action_label.clone(),
            format!("Step complete: {}", step.suggested_action_label),
            format!("Matched {} cleanly.", step.cr_reference),
            step.cr_reference.clone(),
            Vec::new(),
        );

        // Mirror progress into the live `ef-interactive-duel` tutorial session when the action
        // is legal in its current phase (never fails coach progression).
        if !self.interactive.is_complete() {
            let is_legal = self
                .interactive
                .legal_actions()
                .iter()
                .any(|a| a.action_id == step.expected_action_id);
            if is_legal {
                let _ = self.interactive.apply_action(&step.expected_action_id)?;
            }
        }

        self.step_index = self.step_index.saturating_add(1);
        self.current_hint_tier = HintTier::Nudge;
        self.hint_surfaced_on_step = false;
        self.consecutive_misses_on_step = 0;

        let total_steps = self
            .lessons
            .iter()
            .find(|l| l.kind == lesson_kind)
            .map_or(0, |l| l.steps.len());
        let lesson_done = self.step_index >= total_steps;

        if let Some(entry) = self.mastery.get_mut(&lesson_kind) {
            entry.started = true;
            entry.steps_completed = self.step_index.min(total_steps);
            if was_demonstrated {
                entry.demonstrated_steps = entry.demonstrated_steps.saturating_add(1);
            } else {
                entry.independent_steps = entry.independent_steps.saturating_add(1);
            }
            if lesson_done {
                entry.completed = true;
            }
            entry.recompute();
        }

        if lesson_done {
            let _ = self.completed_lessons.insert(lesson_kind);
            let _ = self.sync_profile_save()?;
        }

        Ok(())
    }
}
