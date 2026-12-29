//! Stateful MTG Arena-style 5-chapter interactive tutorial engine.

use ef_decklist_import::import_decklist;
use serde::{Deserialize, Serialize};

use crate::chapters::{ChapterSpec, ChapterStepSpec, chapter_spec, scripted_stack_entry};
use crate::types::{
    ArrowDirection, BoardSnapshot, ChapterSummary, CoachMessage, DeckIssueKind,
    DeckValidationIssue, HintPayload, HintTier, LethalPreview, NarratorPersona, PlayerStepCommand,
    PulseHint, ScriptedOpponentEvent, SpotlightHighlight, StackEntry, StepOutcome, TutorialCardRef,
    TutorialChapterId, TutorialError, TutorialProgressSave,
};

/// Widget id spotlighted during mistake recovery pauses.
pub const UNDO_BUTTON_WIDGET_ID: &str = "coach.button.undo_last_step";

/// Maximum number of undo checkpoints retained in memory per session.
pub const MAX_UNDO_STACK_LEN: usize = 64;

/// Active mistake pause state surfaced to the UI while awaiting Undo or retry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MistakeState {
    /// Machine-readable mistake category.
    pub mistake_kind: String,
    /// Gentle, non-punitive explanation shown by the coach.
    pub explanation: String,
    /// Narrator delivering the recovery guidance.
    pub speaker: NarratorPersona,
    /// Current adaptive hint tier offered to help recover.
    pub hint_tier: HintTier,
    /// Exact hint payload accompanying this pause.
    pub hint: HintPayload,
}

#[derive(Debug, Clone)]
struct UndoCheckpoint {
    step_index: usize,
    board: BoardSnapshot,
    hint_tier: HintTier,
    completed_in_session: bool,
    active_mistake: Option<MistakeState>,
}

/// Headless, deterministic 5-chapter hand-holding onboarding tutorial engine.
#[derive(Debug, Clone)]
pub struct InteractiveTutorialEngine {
    save: TutorialProgressSave,
    active_spec: Option<ChapterSpec>,
    step_index: usize,
    chapter_completed_in_session: bool,
    board: BoardSnapshot,
    hint_tier: HintTier,
    hint_requested_on_step: bool,
    active_mistake: Option<MistakeState>,
    undo_stack: Vec<UndoCheckpoint>,
    last_opponent_events: Vec<ScriptedOpponentEvent>,
}

impl Default for InteractiveTutorialEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl InteractiveTutorialEngine {
    /// Creates a fresh tutorial engine with only Chapter 1 unlocked.
    #[must_use]
    pub fn new() -> Self {
        let first_spec = chapter_spec(TutorialChapterId::LandsManaCasting);
        let board = first_spec.initial_board.clone();
        Self {
            save: TutorialProgressSave::new(),
            active_spec: None,
            step_index: 0,
            chapter_completed_in_session: false,
            board,
            hint_tier: HintTier::Nudge,
            hint_requested_on_step: false,
            active_mistake: None,
            undo_stack: Vec::new(),
            last_opponent_events: Vec::new(),
        }
    }

    /// Restores an engine from an existing [`TutorialProgressSave`].
    ///
    /// If the save records an active chapter, its spec is reloaded and positioned
    /// at `active_step_index` (clamped safely to the chapter's step count).
    #[must_use]
    pub fn from_save(save: TutorialProgressSave) -> Self {
        let (active_spec, step_index, board) = match save.active_chapter {
            Some(ch) if save.is_chapter_unlocked(ch) => {
                let spec = chapter_spec(ch);
                let idx = save.active_step_index.min(spec.steps.len());
                let board = spec.initial_board.clone();
                (Some(spec), idx, board)
            }
            _ => {
                let spec = chapter_spec(TutorialChapterId::LandsManaCasting);
                (None, 0, spec.initial_board)
            }
        };
        let chapter_completed_in_session = active_spec
            .as_ref()
            .is_some_and(|s| step_index >= s.steps.len());
        Self {
            save,
            active_spec,
            step_index,
            chapter_completed_in_session,
            board,
            hint_tier: HintTier::Nudge,
            hint_requested_on_step: false,
            active_mistake: None,
            undo_stack: Vec::new(),
            last_opponent_events: Vec::new(),
        }
    }

    /// Loads an engine directly from serialized save JSON.
    pub fn load_save_json(json: &str) -> Result<Self, TutorialError> {
        let save = TutorialProgressSave::from_json(json)?;
        Ok(Self::from_save(save))
    }

    /// Serializes the persistent progress save to pretty JSON.
    pub fn save_json(&self) -> Result<String, TutorialError> {
        self.save.to_json()
    }

    /// Returns a read-only reference to the persistent progress save.
    #[must_use]
    pub const fn progress_save(&self) -> &TutorialProgressSave {
        &self.save
    }

    /// Marks the onboarding tutorial as skipped while preserving all unlocked/completed state.
    pub fn skip_tutorial(&mut self) {
        self.save.skip_tutorial = true;
    }

    /// Clears the skip flag so the player can resume onboarding right where they left off.
    pub fn resume_tutorial(&mut self) {
        self.save.skip_tutorial = false;
    }

    /// Returns `true` if the player previously opted to skip onboarding.
    #[must_use]
    pub const fn is_skipped(&self) -> bool {
        self.save.skip_tutorial
    }

    /// Starts (or replays) an unlocked tutorial chapter from step 0.
    pub fn start_chapter(
        &mut self,
        chapter: TutorialChapterId,
    ) -> Result<CoachMessage, TutorialError> {
        if !self.save.is_chapter_unlocked(chapter) {
            return Err(TutorialError::ChapterLocked(chapter));
        }
        let spec = chapter_spec(chapter);
        let opening_prompt = spec
            .steps
            .first()
            .map(|s| s.prompt.clone())
            .unwrap_or_else(|| spec.completion_message.clone());
        self.board = spec.initial_board.clone();
        self.active_spec = Some(spec);
        self.step_index = 0;
        self.chapter_completed_in_session = false;
        self.hint_tier = HintTier::Nudge;
        self.hint_requested_on_step = false;
        self.active_mistake = None;
        self.undo_stack.clear();
        self.last_opponent_events.clear();
        self.save.active_chapter = Some(chapter);
        self.save.active_step_index = 0;
        Ok(opening_prompt)
    }

    /// Explicitly replays a chapter that is already unlocked or completed.
    pub fn replay_chapter(
        &mut self,
        chapter: TutorialChapterId,
    ) -> Result<CoachMessage, TutorialError> {
        self.start_chapter(chapter)
    }

    /// Returns the currently active chapter id, if any.
    #[must_use]
    pub fn current_chapter(&self) -> Option<TutorialChapterId> {
        self.active_spec.as_ref().map(|s| s.id)
    }

    /// Returns the zero-based step index within the active chapter.
    #[must_use]
    pub const fn current_step_index(&self) -> usize {
        self.step_index
    }

    /// Returns the current step spec if a chapter is active and not yet finished.
    #[must_use]
    pub fn current_step_spec(&self) -> Option<&ChapterStepSpec> {
        self.active_spec
            .as_ref()
            .and_then(|spec| spec.steps.get(self.step_index))
    }

    /// Returns the current step id, if any.
    #[must_use]
    pub fn current_step_id(&self) -> Option<&str> {
        self.current_step_spec().map(|s| s.id.as_str())
    }

    /// Returns the active spotlight directive.
    ///
    /// When paused on a mistake, the spotlight redirects urgently to the
    /// `UndoLastStep` recovery button (`coach.button.undo_last_step`).
    #[must_use]
    pub fn current_spotlight(&self) -> Option<SpotlightHighlight> {
        if self.active_mistake.is_some() {
            return Some(SpotlightHighlight::new(
                UNDO_BUTTON_WIDGET_ID,
                ArrowDirection::Up,
                PulseHint::Recovery,
            ));
        }
        self.current_step_spec().map(|s| s.spotlight.clone())
    }

    /// Returns the current coach prompt (or mistake pause message when paused).
    #[must_use]
    pub fn current_prompt(&self) -> Option<CoachMessage> {
        if let Some(m) = &self.active_mistake {
            return Some(CoachMessage {
                speaker: m.speaker,
                headline: "Let's Pause & Rewind".to_owned(),
                body: m.explanation.clone(),
                cr_reference: m.hint.cr_reference.clone(),
                is_mistake_pause: true,
            });
        }
        if self.chapter_completed_in_session {
            return self
                .active_spec
                .as_ref()
                .map(|s| s.completion_message.clone());
        }
        self.current_step_spec().map(|s| s.prompt.clone())
    }

    /// Returns the live tutorial board / stack / deckbuilder snapshot.
    #[must_use]
    pub const fn current_board(&self) -> &BoardSnapshot {
        &self.board
    }

    /// Returns the active mistake pause state, if any.
    #[must_use]
    pub const fn active_mistake(&self) -> Option<&MistakeState> {
        self.active_mistake.as_ref()
    }

    /// Returns the current adaptive hint tier for the active step.
    #[must_use]
    pub const fn current_hint_tier(&self) -> HintTier {
        self.hint_tier
    }

    /// Returns how many checkpoints are currently available on the undo stack.
    #[must_use]
    pub const fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    /// Returns the opponent events fired during the most recent step advancement.
    #[must_use]
    pub fn last_opponent_events(&self) -> &[ScriptedOpponentEvent] {
        &self.last_opponent_events
    }

    /// Returns chapter picker summary rows for all 5 chapters.
    #[must_use]
    pub fn available_chapters(&self) -> Vec<ChapterSummary> {
        TutorialChapterId::ALL
            .into_iter()
            .map(|id| {
                let spec = chapter_spec(id);
                let rec = self.save.records.get(id.slug());
                ChapterSummary {
                    id,
                    number: id.number(),
                    title: id.title().to_owned(),
                    subtitle: id.subtitle().to_owned(),
                    narrator: id.primary_narrator(),
                    step_count: spec.steps.len(),
                    unlocked: self.save.is_chapter_unlocked(id),
                    completed: self.save.is_chapter_completed(id),
                    completions: rec.map_or(0, |r| r.completions),
                }
            })
            .collect()
    }

    /// Requests the next escalating hint (`Nudge -> Specific -> ShowExactClick`).
    pub fn request_hint(&mut self) -> Result<HintPayload, TutorialError> {
        let chapter_id = self
            .current_chapter()
            .ok_or(TutorialError::NoActiveChapter)?;
        let step = self
            .current_step_spec()
            .cloned()
            .ok_or(TutorialError::NoActiveChapter)?;

        if self.hint_requested_on_step {
            self.hint_tier = self.hint_tier.escalate();
        } else {
            self.hint_requested_on_step = true;
        }
        let payload = step.hint_for_tier(self.hint_tier);

        self.save.hints_used_total = self.save.hints_used_total.saturating_add(1);
        if let Some(rec) = self.save.records.get_mut(chapter_id.slug()) {
            rec.hints_used = rec.hints_used.saturating_add(1);
        }
        Ok(payload)
    }

    /// Rewinds cleanly to the previous checkpoint with zero penalty.
    pub fn undo_last_step(&mut self) -> Result<StepOutcome, TutorialError> {
        let chapter_id = self
            .current_chapter()
            .ok_or(TutorialError::NoActiveChapter)?;
        let checkpoint = self.undo_stack.pop().ok_or(TutorialError::NothingToUndo)?;
        self.step_index = checkpoint.step_index;
        self.board = checkpoint.board;
        self.hint_tier = checkpoint.hint_tier;
        self.chapter_completed_in_session = checkpoint.completed_in_session;
        self.active_mistake = checkpoint.active_mistake;
        self.save.active_step_index = self.step_index;
        self.save.undos_total = self.save.undos_total.saturating_add(1);
        if let Some(rec) = self.save.records.get_mut(chapter_id.slug()) {
            rec.undos_used = rec.undos_used.saturating_add(1);
        }
        Ok(StepOutcome::Undone {
            restored_step_index: self.step_index,
            message: "No harm done - rewound cleanly. Try again whenever you're ready.".to_owned(),
        })
    }

    /// Processes a player step command inside the active chapter.
    pub fn submit_command(
        &mut self,
        command: PlayerStepCommand,
    ) -> Result<StepOutcome, TutorialError> {
        if matches!(command, PlayerStepCommand::UndoLastStep) {
            return self.undo_last_step();
        }
        if matches!(command, PlayerStepCommand::RequestHint) {
            let hint = self.request_hint()?;
            let chapter_id = self
                .current_chapter()
                .ok_or(TutorialError::NoActiveChapter)?;
            let total = self
                .save
                .records
                .get(chapter_id.slug())
                .map_or(0, |r| r.hints_used);
            return Ok(StepOutcome::HintIssued {
                hint,
                total_hints_used_in_chapter: total,
            });
        }

        let chapter_id = self
            .current_chapter()
            .ok_or(TutorialError::NoActiveChapter)?;
        let Some(step) = self.current_step_spec().cloned() else {
            return Ok(StepOutcome::NoOp {
                reason: "Chapter already complete. Replay this chapter or start the next one."
                    .to_owned(),
            });
        };

        // Allow non-destructive combat inspection of any non-target pair at any time.
        if let PlayerStepCommand::InspectCombatPreview {
            ref attacker_id,
            ref blocker_id,
        } = command
        {
            let is_step_target = (step.id == "c2_inspect_deathtouch"
                && attacker_id == "express_guard"
                && blocker_id.as_deref() == Some("mire_viper"))
                || (step.id == "c2_preview_first_strike"
                    && attacker_id == "canopy_archer"
                    && blocker_id.as_deref() == Some("dusk_glider"));
            if !is_step_target {
                let preview =
                    compute_lethal_preview(&self.board, attacker_id, blocker_id.as_deref());
                self.board.combat_preview = Some(preview.clone());
                return Ok(StepOutcome::PreviewUpdated {
                    preview,
                    coach_note: "Combat math preview updated. No step consumed.".to_owned(),
                });
            }
        }

        match self.evaluate_step(&step, &command) {
            StepEval::Advance => Ok(self.apply_step_advance(chapter_id, &step, &command)),
            StepEval::Mistake {
                mistake_kind,
                explanation,
                speaker,
            } => Ok(self.trigger_mistake_pause(
                chapter_id,
                &step,
                mistake_kind,
                explanation,
                speaker,
            )),
            StepEval::NoOp(reason) => Ok(StepOutcome::NoOp { reason }),
        }
    }

    /// Computes a deterministic 64-bit FNV-1a hex digest covering progress and board state.
    #[must_use]
    pub fn deterministic_digest(&self) -> String {
        let mut hasher = Fnv64::new();
        hasher.write_u32(self.save.schema_version);
        hasher.write_u8(u8::from(self.save.skip_tutorial));
        hasher.write_u32(self.save.hints_used_total);
        hasher.write_u32(self.save.mistakes_total);
        hasher.write_u32(self.save.undos_total);
        hasher.write_str(
            self.current_chapter()
                .map_or("none", TutorialChapterId::slug),
        );
        hasher.write_usize(self.step_index);
        hasher.write_u8(self.hint_tier.ordinal());
        hasher.write_u8(u8::from(self.chapter_completed_in_session));
        for ch in &self.save.unlocked_chapters {
            hasher.write_str("u:");
            hasher.write_str(ch.slug());
        }
        for ch in &self.save.completed_chapters {
            hasher.write_str("c:");
            hasher.write_str(ch.slug());
        }
        for (k, rec) in &self.save.records {
            hasher.write_str(k);
            hasher.write_u32(rec.completions);
            hasher.write_u32(rec.hints_used);
            hasher.write_u32(rec.mistakes_made);
            hasher.write_u32(rec.undos_used);
        }
        hasher.write_u32(self.board.turn);
        hasher.write_i32(self.board.player_life);
        hasher.write_i32(self.board.opponent_life);
        hasher.write_u32(self.board.player_mana_available);
        hasher.write_u32(self.board.commander_tax);
        hasher.write_i32(self.board.commander_damage_dealt);
        hasher.write_usize(self.board.stack.len());
        hasher.write_usize(self.board.imported_card_count);
        hasher.write_u8(u8::from(self.board.rule0_override_enabled));
        for issue in &self.board.deck_issues {
            hasher.write_str(&issue.card_name);
            hasher.write_u8(u8::from(issue.resolved));
        }
        format!("{:016x}", hasher.finish())
    }

    fn push_undo_checkpoint(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_STACK_LEN {
            let overflow = self.undo_stack.len() - (MAX_UNDO_STACK_LEN - 1);
            self.undo_stack.drain(..overflow);
        }
        self.undo_stack.push(UndoCheckpoint {
            step_index: self.step_index,
            board: self.board.clone(),
            hint_tier: self.hint_tier,
            completed_in_session: self.chapter_completed_in_session,
            active_mistake: None,
        });
    }

    fn trigger_mistake_pause(
        &mut self,
        chapter_id: TutorialChapterId,
        step: &ChapterStepSpec,
        mistake_kind: &'static str,
        explanation: String,
        speaker: NarratorPersona,
    ) -> StepOutcome {
        self.push_undo_checkpoint();
        if self.active_mistake.is_some() || self.hint_requested_on_step {
            self.hint_tier = self.hint_tier.escalate();
        } else {
            self.hint_requested_on_step = true;
        }
        let hint = step.hint_for_tier(self.hint_tier);
        let state = MistakeState {
            mistake_kind: mistake_kind.to_owned(),
            explanation: explanation.clone(),
            speaker,
            hint_tier: self.hint_tier,
            hint: hint.clone(),
        };
        self.active_mistake = Some(state);
        self.save.mistakes_total = self.save.mistakes_total.saturating_add(1);
        if let Some(rec) = self.save.records.get_mut(chapter_id.slug()) {
            rec.mistakes_made = rec.mistakes_made.saturating_add(1);
        }
        StepOutcome::MistakePaused {
            mistake_kind: mistake_kind.to_owned(),
            explanation,
            speaker,
            current_hint_tier: self.hint_tier,
            hint,
            undo_available: !self.undo_stack.is_empty(),
            undo_widget_id: UNDO_BUTTON_WIDGET_ID.to_owned(),
        }
    }

    fn apply_step_advance(
        &mut self,
        chapter_id: TutorialChapterId,
        step: &ChapterStepSpec,
        command: &PlayerStepCommand,
    ) -> StepOutcome {
        self.push_undo_checkpoint();
        self.active_mistake = None;
        self.apply_board_mutation(&step.id, command);

        let opponent_events = step.opponent_follow_up.clone();
        self.last_opponent_events = opponent_events.clone();
        if let Some(stack_entry) = scripted_stack_entry(&step.id) {
            self.board.stack.push(stack_entry);
        }

        let total_steps = self.active_spec.as_ref().map_or(0, |s| s.steps.len());
        self.step_index = self.step_index.saturating_add(1);
        self.hint_tier = HintTier::Nudge;
        self.hint_requested_on_step = false;
        self.save.active_step_index = self.step_index;

        if self.step_index >= total_steps {
            self.chapter_completed_in_session = true;
            let next_unlocked = self.save.mark_completed(chapter_id);
            let completion_msg = self
                .active_spec
                .as_ref()
                .map(|s| s.completion_message.clone())
                .unwrap_or_else(|| step.prompt.clone());
            return StepOutcome::Advanced {
                step_index: self.step_index,
                total_steps,
                step_id: step.id.clone(),
                message: completion_msg,
                opponent_events,
                chapter_completed: true,
                next_chapter_unlocked: next_unlocked,
            };
        }

        let next_step = self
            .active_spec
            .as_ref()
            .and_then(|s| s.steps.get(self.step_index))
            .cloned();
        let next_msg = next_step
            .as_ref()
            .map_or_else(|| step.prompt.clone(), |s| s.prompt.clone());
        if let Some(ns) = next_step {
            self.board.phase = ns.phase;
        }

        StepOutcome::Advanced {
            step_index: self.step_index,
            total_steps,
            step_id: step.id.clone(),
            message: next_msg,
            opponent_events,
            chapter_completed: false,
            next_chapter_unlocked: None,
        }
    }

    fn evaluate_step(&self, step: &ChapterStepSpec, command: &PlayerStepCommand) -> StepEval {
        match step.id.as_str() {
            // -- Chapter 1: Lands, Mana & Casting -------------------------
            "c1_play_land" => match command {
                PlayerStepCommand::PlayLand { card_id } if card_id == "island_1" => {
                    StepEval::Advance
                }
                PlayerStepCommand::CastSpell { .. } => StepEval::Mistake {
                    mistake_kind: "cast_before_land",
                    explanation: "Whoa - always consider playing your land before casting spells so you have enough mana on curve.".to_owned(),
                    speaker: NarratorPersona::Himeko,
                },
                PlayerStepCommand::PassTurn => StepEval::Mistake {
                    mistake_kind: "skipped_land_drop",
                    explanation: "Don't pass the turn with an unplayed Island in hand! Playing one land each turn is free momentum.".to_owned(),
                    speaker: NarratorPersona::Stelle,
                },
                _ => StepEval::NoOp("Play Island from hand to start the turn.".to_owned()),
            },
            "c1_tap_land_1" => match command {
                PlayerStepCommand::TapManaSource { card_id } if card_id == "island_1" => {
                    StepEval::Advance
                }
                PlayerStepCommand::CastSpell { .. } => StepEval::Mistake {
                    mistake_kind: "cast_without_mana",
                    explanation: "You don't have enough mana floating yet. Tap your Island first to add {U} to your mana pool.".to_owned(),
                    speaker: NarratorPersona::DanHeng,
                },
                PlayerStepCommand::PassTurn => StepEval::Mistake {
                    mistake_kind: "passed_with_mana_open",
                    explanation: "Your lands are still untapped and you can cast Express Trail Scout this turn.".to_owned(),
                    speaker: NarratorPersona::Himeko,
                },
                _ => StepEval::NoOp("Tap `island_1` to produce blue mana.".to_owned()),
            },
            "c1_tap_land_2" => match command {
                PlayerStepCommand::TapManaSource { card_id } if card_id == "plains_1" => {
                    StepEval::Advance
                }
                PlayerStepCommand::CastSpell { .. } => StepEval::Mistake {
                    mistake_kind: "short_one_mana",
                    explanation: "You have 1 mana floating, but Express Trail Scout costs 2 ({1}{U}). Tap Plains for the second mana.".to_owned(),
                    speaker: NarratorPersona::DanHeng,
                },
                _ => StepEval::NoOp("Tap `plains_1` to reach 2 total mana.".to_owned()),
            },
            "c1_cast_creature" => match command {
                PlayerStepCommand::CastSpell { card_id, .. } if card_id == "trail_scout" => {
                    StepEval::Advance
                }
                PlayerStepCommand::CastSpell { card_id, .. } if card_id == "star_archive" => {
                    StepEval::Mistake {
                        mistake_kind: "cannot_afford_spell",
                        explanation: "Astral Archive costs {3}{U} (4 mana), and you only have 2 mana floating. Pick Express Trail Scout instead.".to_owned(),
                        speaker: NarratorPersona::DanHeng,
                    }
                }
                PlayerStepCommand::PassTurn => StepEval::Mistake {
                    mistake_kind: "passed_without_casting",
                    explanation: "You tapped both lands for mana - spend it on Express Trail Scout before passing the turn!".to_owned(),
                    speaker: NarratorPersona::Stelle,
                },
                _ => StepEval::NoOp("Cast `trail_scout` using your 2 floating mana.".to_owned()),
            },
            "c1_pass_turn" => match command {
                PlayerStepCommand::PassTurn => StepEval::Advance,
                _ => StepEval::NoOp("Click Pass Turn to let your opponent act.".to_owned()),
            },
            "c1_acknowledge_turn2" => match command {
                PlayerStepCommand::AcknowledgeStep => StepEval::Advance,
                _ => StepEval::NoOp("Click Continue to finish Chapter 1.".to_owned()),
            },

            // -- Chapter 2: Combat, Blocking & Keywords -------------------
            "c2_inspect_deathtouch" => match command {
                PlayerStepCommand::InspectCombatPreview {
                    attacker_id,
                    blocker_id,
                } if attacker_id == "express_guard"
                    && blocker_id.as_deref() == Some("mire_viper") =>
                {
                    StepEval::Advance
                }
                PlayerStepCommand::DeclareAttackers { attacker_ids }
                    if attacker_ids.iter().any(|id| id == "express_guard") =>
                {
                    StepEval::Mistake {
                        mistake_kind: "blind_deathtouch_attack",
                        explanation: "Pause! Mire Viper has Deathtouch - even 1 damage kills your 4/4 Express Vanguard. Undo and check the lethal preview first.".to_owned(),
                        speaker: NarratorPersona::DanHeng,
                    }
                }
                _ => StepEval::NoOp(
                    "Inspect the combat preview for `express_guard` vs `mire_viper`.".to_owned(),
                ),
            },
            "c2_declare_evasion_and_trample" => match command {
                PlayerStepCommand::DeclareAttackers { attacker_ids } => {
                    if attacker_ids.iter().any(|id| id == "express_guard") {
                        return StepEval::Mistake {
                            mistake_kind: "attacked_into_deathtouch",
                            explanation: "Express Vanguard walks straight into Mire Viper's Deathtouch. Leave it back and attack with Star Kite and Trail Behemoth instead.".to_owned(),
                            speaker: NarratorPersona::Stelle,
                        };
                    }
                    let has_kite = attacker_ids.iter().any(|id| id == "star_kite");
                    let has_behemoth = attacker_ids.iter().any(|id| id == "trail_behemoth");
                    if has_kite && has_behemoth {
                        StepEval::Advance
                    } else {
                        StepEval::Mistake {
                            mistake_kind: "incomplete_attack_line",
                            explanation: "Send both Star Kite (Flying + Lifelink) and Trail Behemoth (Trample) together for maximum pressure.".to_owned(),
                            speaker: NarratorPersona::DanHeng,
                        }
                    }
                }
                _ => StepEval::NoOp(
                    "Declare `star_kite` and `trail_behemoth` as attackers.".to_owned(),
                ),
            },
            "c2_assign_reach_blocker" => match command {
                PlayerStepCommand::AssignBlocker {
                    blocker_id,
                    attacker_id,
                } if blocker_id == "canopy_archer" && attacker_id == "dusk_glider" => {
                    StepEval::Advance
                }
                PlayerStepCommand::AssignBlocker { blocker_id, .. }
                    if blocker_id != "canopy_archer" =>
                {
                    StepEval::Mistake {
                        mistake_kind: "illegal_ground_blocker",
                        explanation: "Dusk Glider has Flying - ground-only creatures cannot block it. Use Canopy Archer (Reach + First Strike).".to_owned(),
                        speaker: NarratorPersona::DanHeng,
                    }
                }
                PlayerStepCommand::ResolveCombatDamage => StepEval::Mistake {
                    mistake_kind: "missed_reach_block",
                    explanation: "You left Dusk Glider unblocked even though Canopy Archer can safely intercept it with Reach and First Strike.".to_owned(),
                    speaker: NarratorPersona::Himeko,
                },
                _ => StepEval::NoOp(
                    "Assign `canopy_archer` to block `dusk_glider`.".to_owned(),
                ),
            },
            "c2_preview_first_strike" => match command {
                PlayerStepCommand::InspectCombatPreview {
                    attacker_id,
                    blocker_id,
                } if attacker_id == "canopy_archer"
                    && blocker_id.as_deref() == Some("dusk_glider") =>
                {
                    StepEval::Advance
                }
                _ => StepEval::NoOp(
                    "Preview `canopy_archer` vs `dusk_glider` to confirm First Strike survival."
                        .to_owned(),
                ),
            },
            "c2_resolve_combat" => match command {
                PlayerStepCommand::ResolveCombatDamage => StepEval::Advance,
                _ => StepEval::NoOp("Resolve combat damage to apply First Strike.".to_owned()),
            },
            "c2_pass_turn" => match command {
                PlayerStepCommand::PassTurn => StepEval::Advance,
                _ => StepEval::NoOp("Pass the turn to finish Chapter 2.".to_owned()),
            },

            // -- Chapter 3: Instant Speed & The Stack ---------------------
            "c3_pass_to_opponent" => match command {
                PlayerStepCommand::PassTurn => StepEval::Advance,
                PlayerStepCommand::CastInstantResponse { .. } => StepEval::Mistake {
                    mistake_kind: "no_spell_to_counter",
                    explanation: "Nothing is on the stack yet! Hold your blue mana open and pass the turn first.".to_owned(),
                    speaker: NarratorPersona::DanHeng,
                },
                _ => StepEval::NoOp("Pass the turn with mana open.".to_owned()),
            },
            "c3_counterspell_response" => match command {
                PlayerStepCommand::CastInstantResponse {
                    card_id,
                    target_stack_id,
                } if card_id == "negate_spark" && target_stack_id == "opp_blast_1" => {
                    StepEval::Advance
                }
                PlayerStepCommand::PassPriority | PlayerStepCommand::ResolveTopOfStack => {
                    StepEval::Mistake {
                        mistake_kind: "let_removal_resolve",
                        explanation: "Passing priority lets Voidflare Blast destroy your Star Kite! Undo and respond with Negate Spark on the stack.".to_owned(),
                        speaker: NarratorPersona::Himeko,
                    }
                }
                PlayerStepCommand::CastInstantResponse { card_id, .. }
                    if card_id == "phase_shift" =>
                {
                    StepEval::Mistake {
                        mistake_kind: "wrong_instant_choice",
                        explanation: "Save Phase Shift for the artifact spell coming up. Use Negate Spark to counter Voidflare Blast cleanly.".to_owned(),
                        speaker: NarratorPersona::DanHeng,
                    }
                }
                _ => StepEval::NoOp(
                    "Cast `negate_spark` targeting `opp_blast_1`.".to_owned(),
                ),
            },
            "c3_resolve_counter" | "c3_resolve_fizzle" => match command {
                PlayerStepCommand::ResolveTopOfStack => StepEval::Advance,
                _ => StepEval::NoOp("Resolve the top spell on the LIFO stack.".to_owned()),
            },
            "c3_fizzle_target" => match command {
                PlayerStepCommand::CastInstantResponse {
                    card_id,
                    target_stack_id,
                } if card_id == "phase_shift" && target_stack_id == "opp_shatter_2" => {
                    StepEval::Advance
                }
                PlayerStepCommand::PassPriority | PlayerStepCommand::ResolveTopOfStack => {
                    StepEval::Mistake {
                        mistake_kind: "let_artifact_break",
                        explanation: "If you pass priority, Shatter Relic destroys Sol Ring. Undo and cast Phase Shift to make it fizzle under CR 608.2b!".to_owned(),
                        speaker: NarratorPersona::Stelle,
                    }
                }
                _ => StepEval::NoOp(
                    "Cast `phase_shift` targeting `opp_shatter_2`.".to_owned(),
                ),
            },

            // -- Chapter 4: Commander & The Command Zone ------------------
            "c4_briefing" => match command {
                PlayerStepCommand::AcknowledgeStep => StepEval::Advance,
                _ => StepEval::NoOp("Click Continue to begin casting your Commander.".to_owned()),
            },
            "c4_cast_commander_first" | "c4_recast_with_tax" => match command {
                PlayerStepCommand::CastSpell { card_id, .. }
                    if card_id == "cmd_astral_captain" =>
                {
                    StepEval::Advance
                }
                PlayerStepCommand::PassTurn => StepEval::Mistake {
                    mistake_kind: "left_commander_waiting",
                    explanation: "You have plenty of mana to bring Astral Captain straight out of the Command Zone right now!".to_owned(),
                    speaker: NarratorPersona::Stelle,
                },
                _ => StepEval::NoOp("Cast `cmd_astral_captain` from the Command Zone.".to_owned()),
            },
            "c4_command_zone_replacement" => match command {
                PlayerStepCommand::ChooseCommandZoneReplacement {
                    return_to_command_zone: true,
                } => StepEval::Advance,
                PlayerStepCommand::ChooseCommandZoneReplacement {
                    return_to_command_zone: false,
                } => StepEval::Mistake {
                    mistake_kind: "commander_left_in_graveyard",
                    explanation: "Sending your Commander to the graveyard locks it away from easy recasting. Undo and choose 'Return to Command Zone' under CR 903.9a.".to_owned(),
                    speaker: NarratorPersona::DanHeng,
                },
                _ => StepEval::NoOp(
                    "Answer the CR 903.9a Command Zone replacement prompt.".to_owned(),
                ),
            },
            "c4_commander_damage_attack" => match command {
                PlayerStepCommand::DeclareAttackers { attacker_ids }
                    if attacker_ids.iter().any(|id| id == "cmd_astral_captain") =>
                {
                    StepEval::Advance
                }
                PlayerStepCommand::PassTurn => StepEval::Mistake {
                    mistake_kind: "missed_lethal_commander_swing",
                    explanation: "Astral Captain has Haste and Flying - swinging right now deals 21 cumulative commander damage for the win!".to_owned(),
                    speaker: NarratorPersona::Stelle,
                },
                _ => StepEval::NoOp("Declare `cmd_astral_captain` as attacker.".to_owned()),
            },
            "c4_resolve_commander_win" => match command {
                PlayerStepCommand::ResolveCombatDamage => StepEval::Advance,
                _ => StepEval::NoOp("Resolve combat damage to confirm the 21-damage win.".to_owned()),
            },

            // -- Chapter 5: Deckbuilding, Imports & Rule-0 ----------------
            "c5_import_decklist" => match command {
                PlayerStepCommand::ImportDecklist { raw_text } => {
                    match import_decklist(raw_text, None) {
                        Ok(parsed) if parsed.total_cards() > 0 => StepEval::Advance,
                        _ => StepEval::Mistake {
                            mistake_kind: "invalid_decklist_import",
                            explanation: "That decklist was empty or couldn't be parsed. Paste the starter list with a Commander and Deck section.".to_owned(),
                            speaker: NarratorPersona::Himeko,
                        },
                    }
                }
                PlayerStepCommand::VerifyDeckReady => StepEval::Mistake {
                    mistake_kind: "verify_before_import",
                    explanation: "Import a decklist first before trying to verify readiness.".to_owned(),
                    speaker: NarratorPersona::DanHeng,
                },
                _ => StepEval::NoOp("Import a decklist string to begin validation.".to_owned()),
            },
            "c5_fix_color_identity" => match command {
                PlayerStepCommand::ReplaceDeckCard { old_card, new_card }
                    if old_card.eq_ignore_ascii_case("Swords to Plowshares")
                        && !new_card.trim().is_empty()
                        && !new_card.eq_ignore_ascii_case("Swords to Plowshares") =>
                {
                    StepEval::Advance
                }
                PlayerStepCommand::VerifyDeckReady => StepEval::Mistake {
                    mistake_kind: "unresolved_color_identity",
                    explanation: "Swords to Plowshares is White ({W}) and breaks Astral Captain's UR color identity. Undo and replace it first.".to_owned(),
                    speaker: NarratorPersona::DanHeng,
                },
                _ => StepEval::NoOp(
                    "Replace `Swords to Plowshares` with an on-color card like `Lightning Bolt`."
                        .to_owned(),
                ),
            },
            "c5_remove_banned_card" => match command {
                PlayerStepCommand::RemoveDeckCard { card_name }
                    if card_name.eq_ignore_ascii_case("Primeval Titan") =>
                {
                    StepEval::Advance
                }
                PlayerStepCommand::VerifyDeckReady => StepEval::Mistake {
                    mistake_kind: "unresolved_banlist_card",
                    explanation: "Primeval Titan is still on the Commander banlist! Remove it before finalizing your deck.".to_owned(),
                    speaker: NarratorPersona::DanHeng,
                },
                _ => StepEval::NoOp("Remove `Primeval Titan` from the decklist.".to_owned()),
            },
            "c5_enable_rule0" => match command {
                PlayerStepCommand::EnableRule0Override { note } if !note.trim().is_empty() => {
                    StepEval::Advance
                }
                PlayerStepCommand::EnableRule0Override { .. } => StepEval::Mistake {
                    mistake_kind: "empty_rule0_note",
                    explanation: "Add a brief pre-game table note so everyone in the pod sees what Rule-0 exception was approved.".to_owned(),
                    speaker: NarratorPersona::Stelle,
                },
                PlayerStepCommand::VerifyDeckReady => StepEval::Mistake {
                    mistake_kind: "rule0_required",
                    explanation: "Silver-Bordered Express Ticket needs a Lobby Admin Rule-0 override before the deck can queue.".to_owned(),
                    speaker: NarratorPersona::Himeko,
                },
                _ => StepEval::NoOp(
                    "Enable the Lobby Admin Rule-0 override with a short note.".to_owned(),
                ),
            },
            "c5_verify_deck_ready" => match command {
                PlayerStepCommand::VerifyDeckReady => StepEval::Advance,
                _ => StepEval::NoOp("Click Verify Deck Ready to graduate.".to_owned()),
            },
            _ => StepEval::NoOp("Unhandled step.".to_owned()),
        }
    }

    fn apply_board_mutation(&mut self, step_id: &str, command: &PlayerStepCommand) {
        match (step_id, command) {
            ("c1_play_land", PlayerStepCommand::PlayLand { card_id }) => {
                if let Some(card) = take_card(&mut self.board.hand, card_id) {
                    self.board.player_battlefield.push(card);
                    self.board.player_land_dropped = true;
                }
            }
            ("c1_tap_land_1" | "c1_tap_land_2", PlayerStepCommand::TapManaSource { card_id }) => {
                if !self.board.tapped_ids.contains(card_id) {
                    self.board.tapped_ids.push(card_id.clone());
                }
                self.board.player_mana_available =
                    self.board.player_mana_available.saturating_add(1);
            }
            ("c1_cast_creature", PlayerStepCommand::CastSpell { card_id, .. }) => {
                if let Some(card) = take_card(&mut self.board.hand, card_id) {
                    self.board.player_battlefield.push(card);
                    self.board.player_mana_available =
                        self.board.player_mana_available.saturating_sub(2);
                }
            }
            ("c1_pass_turn", PlayerStepCommand::PassTurn) => {
                self.board.opponent_battlefield.push(TutorialCardRef {
                    instance_id: "opp_swamp_1".to_owned(),
                    name: "Swamp".to_owned(),
                    mana_cost: String::new(),
                    card_kind: "land".to_owned(),
                    power: None,
                    toughness: None,
                    keywords: vec![],
                    color_identity: vec!["B".to_owned()],
                });
                self.board.opponent_battlefield.push(TutorialCardRef {
                    instance_id: "voidranger_reaver".to_owned(),
                    name: "Voidranger Reaver".to_owned(),
                    mana_cost: "{B}".to_owned(),
                    card_kind: "creature".to_owned(),
                    power: Some(1),
                    toughness: Some(1),
                    keywords: vec![],
                    color_identity: vec!["B".to_owned()],
                });
                self.board.turn = 2;
                self.board.tapped_ids.clear();
                self.board.player_land_dropped = false;
                self.board.active_player = "player".to_owned();
            }
            (
                "c2_inspect_deathtouch" | "c2_preview_first_strike",
                PlayerStepCommand::InspectCombatPreview {
                    attacker_id,
                    blocker_id,
                },
            ) => {
                self.board.combat_preview = Some(compute_lethal_preview(
                    &self.board,
                    attacker_id,
                    blocker_id.as_deref(),
                ));
            }
            ("c2_declare_evasion_and_trample", PlayerStepCommand::DeclareAttackers { .. }) => {
                // Star Kite (3 Flying, Lifelink) + Trail Behemoth (5 Trample vs 0/2 Moss Wall = 3 trample)
                self.board.opponent_life = self.board.opponent_life.saturating_sub(6);
                self.board.player_life = self.board.player_life.saturating_add(3);
                self.board.turn = 4;
                self.board.active_player = "opponent".to_owned();
            }
            ("c2_resolve_combat", PlayerStepCommand::ResolveCombatDamage) => {
                self.board
                    .opponent_battlefield
                    .retain(|c| c.instance_id != "dusk_glider");
                self.board.active_player = "player".to_owned();
            }
            ("c3_pass_to_opponent", PlayerStepCommand::PassTurn) => {
                self.board.active_player = "opponent".to_owned();
            }
            (
                "c3_counterspell_response" | "c3_fizzle_target",
                PlayerStepCommand::CastInstantResponse {
                    card_id,
                    target_stack_id,
                },
            ) => {
                if let Some(card) = take_card(&mut self.board.hand, card_id) {
                    let cost = if card_id == "negate_spark" { 2 } else { 1 };
                    self.board.player_mana_available =
                        self.board.player_mana_available.saturating_sub(cost);
                    self.board.stack.push(StackEntry {
                        id: format!("player_{card_id}"),
                        spell_name: card.name,
                        controller: "player".to_owned(),
                        target: Some(target_stack_id.clone()),
                        status: "pending".to_owned(),
                    });
                }
            }
            ("c3_resolve_counter", PlayerStepCommand::ResolveTopOfStack) => {
                // Pop Negate Spark, mark Voidflare Blast countered and clear stack.
                let _ = self.board.stack.pop();
                if let Some(mut opp_spell) = self.board.stack.pop() {
                    opp_spell.status = "countered".to_owned();
                    self.board.graveyard.push("Negate Spark".to_owned());
                }
            }
            ("c3_resolve_fizzle", PlayerStepCommand::ResolveTopOfStack) => {
                let _ = self.board.stack.pop();
                if let Some(mut opp_spell) = self.board.stack.pop() {
                    opp_spell.status = "fizzled".to_owned();
                    self.board.graveyard.push("Phase Shift".to_owned());
                }
            }
            ("c4_cast_commander_first", PlayerStepCommand::CastSpell { card_id, .. }) => {
                if let Some(cmd) = take_card(&mut self.board.command_zone, card_id) {
                    let mana_cost = 4_u32.saturating_add(self.board.commander_tax);
                    self.board.player_mana_available =
                        self.board.player_mana_available.saturating_sub(mana_cost);
                    // Scripted opponent removes commander right after cast so CR 903.9a triggers.
                    self.board.graveyard.push(cmd.name.clone());
                    self.board.commander_tax = self.board.commander_tax.saturating_add(2);
                }
            }
            (
                "c4_command_zone_replacement",
                PlayerStepCommand::ChooseCommandZoneReplacement {
                    return_to_command_zone: true,
                },
            ) => {
                self.board.graveyard.retain(|n| n != "Astral Captain");
                self.board.command_zone.push(TutorialCardRef {
                    instance_id: "cmd_astral_captain".to_owned(),
                    name: "Astral Captain".to_owned(),
                    mana_cost: "{2}{U}{R}".to_owned(),
                    card_kind: "commander".to_owned(),
                    power: Some(5),
                    toughness: Some(5),
                    keywords: vec!["Haste".to_owned(), "Flying".to_owned()],
                    color_identity: vec!["U".to_owned(), "R".to_owned()],
                });
            }
            ("c4_recast_with_tax", PlayerStepCommand::CastSpell { card_id, .. }) => {
                if let Some(cmd) = take_card(&mut self.board.command_zone, card_id) {
                    let mana_cost = 4_u32.saturating_add(self.board.commander_tax);
                    self.board.player_mana_available =
                        self.board.player_mana_available.saturating_sub(mana_cost);
                    self.board.commander_tax = self.board.commander_tax.saturating_add(2);
                    self.board.player_battlefield.push(cmd);
                }
            }
            ("c4_resolve_commander_win", PlayerStepCommand::ResolveCombatDamage) => {
                self.board.commander_damage_dealt =
                    self.board.commander_damage_dealt.saturating_add(5);
                self.board.opponent_life = self.board.opponent_life.saturating_sub(5);
            }
            ("c5_import_decklist", PlayerStepCommand::ImportDecklist { raw_text }) => {
                if let Ok(parsed) = import_decklist(raw_text, None) {
                    self.board.imported_deck_format = Some(format!("{:?}", parsed.source_format));
                    self.board.imported_card_count = parsed.total_cards() as usize;
                    self.board.deck_issues = vec![
                        DeckValidationIssue {
                            card_name: "Swords to Plowshares".to_owned(),
                            reason: "White ({W}) falls outside Astral Captain's UR color identity."
                                .to_owned(),
                            kind: DeckIssueKind::ColorIdentityViolation,
                            resolved: false,
                        },
                        DeckValidationIssue {
                            card_name: "Primeval Titan".to_owned(),
                            reason: "Banned in standard Commander pods.".to_owned(),
                            kind: DeckIssueKind::BanlistViolation,
                            resolved: false,
                        },
                        DeckValidationIssue {
                            card_name: "Silver-Bordered Express Ticket".to_owned(),
                            reason: "Casual card requiring pre-game Rule-0 pod approval."
                                .to_owned(),
                            kind: DeckIssueKind::Rule0ApprovalNeeded,
                            resolved: false,
                        },
                    ];
                }
            }
            ("c5_fix_color_identity", PlayerStepCommand::ReplaceDeckCard { old_card, .. }) => {
                for issue in &mut self.board.deck_issues {
                    if issue.card_name.eq_ignore_ascii_case(old_card) {
                        issue.resolved = true;
                    }
                }
            }
            ("c5_remove_banned_card", PlayerStepCommand::RemoveDeckCard { card_name }) => {
                for issue in &mut self.board.deck_issues {
                    if issue.card_name.eq_ignore_ascii_case(card_name) {
                        issue.resolved = true;
                    }
                }
                self.board.imported_card_count = self.board.imported_card_count.saturating_sub(1);
            }
            ("c5_enable_rule0", PlayerStepCommand::EnableRule0Override { note }) => {
                self.board.rule0_override_enabled = true;
                self.board.rule0_note = Some(note.clone());
                for issue in &mut self.board.deck_issues {
                    if issue.kind == DeckIssueKind::Rule0ApprovalNeeded {
                        issue.resolved = true;
                    }
                }
            }
            _ => {}
        }
    }
}

enum StepEval {
    Advance,
    Mistake {
        mistake_kind: &'static str,
        explanation: String,
        speaker: NarratorPersona,
    },
    NoOp(String),
}

fn take_card(zone: &mut Vec<TutorialCardRef>, card_id: &str) -> Option<TutorialCardRef> {
    let idx = zone.iter().position(|c| c.instance_id == card_id)?;
    Some(zone.remove(idx))
}

fn find_card<'a>(board: &'a BoardSnapshot, card_id: &str) -> Option<&'a TutorialCardRef> {
    board
        .player_battlefield
        .iter()
        .chain(board.opponent_battlefield.iter())
        .chain(board.command_zone.iter())
        .chain(board.hand.iter())
        .find(|c| c.instance_id == card_id)
}

fn compute_lethal_preview(
    board: &BoardSnapshot,
    attacker_id: &str,
    blocker_id: Option<&str>,
) -> LethalPreview {
    let attacker = find_card(board, attacker_id);
    let blocker = blocker_id.and_then(|id| find_card(board, id));
    let power = attacker.and_then(|c| c.power).unwrap_or(0);
    let toughness = attacker.and_then(|c| c.toughness).unwrap_or(0);
    let has_trample = attacker.is_some_and(|c| c.keywords.iter().any(|k| k == "Trample"));
    let has_lifelink = attacker.is_some_and(|c| c.keywords.iter().any(|k| k == "Lifelink"));
    let has_first_strike = attacker.is_some_and(|c| c.keywords.iter().any(|k| k == "First Strike"));
    let is_commander = attacker.is_some_and(|c| c.card_kind == "commander");

    let blocker_toughness = blocker.and_then(|c| c.toughness);
    let blocker_power = blocker.and_then(|c| c.power).unwrap_or(0);
    let blocker_deathtouch = blocker.is_some_and(|c| c.keywords.iter().any(|k| k == "Deathtouch"));

    let excess_trample_damage = match (has_trample, blocker_toughness) {
        (true, Some(bt)) => power.saturating_sub(bt).max(0),
        _ => 0,
    };
    let life_gained_from_lifelink = if has_lifelink { power.max(0) } else { 0 };
    let projected_commander_damage = if is_commander && blocker.is_none() {
        board.commander_damage_dealt.saturating_add(power)
    } else {
        board.commander_damage_dealt
    };

    let outcome_tag = match blocker_toughness {
        None => "unblocked_lethal",
        Some(bt) if has_first_strike && power >= bt => "attacker_survives_first_strike",
        Some(_) if blocker_deathtouch => "deathtouch_kills_attacker",
        Some(bt) if power >= bt && blocker_power >= toughness => "mutual_death",
        Some(bt) if power >= bt => "attacker_survives_blocker_dies",
        _ => "stalemate",
    };

    LethalPreview {
        attacker_id: attacker_id.to_owned(),
        blocker_id: blocker_id.map(str::to_owned),
        attacker_power: power,
        blocker_toughness,
        excess_trample_damage,
        life_gained_from_lifelink,
        projected_commander_damage,
        outcome_tag: outcome_tag.to_owned(),
    }
}

/// Deterministic 64-bit FNV-1a hasher (no external crates, identical across native & wasm32).
struct Fnv64(u64);

impl Fnv64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    const fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    fn write_str(&mut self, s: &str) {
        self.write_bytes(s.as_bytes());
        self.write_bytes(&[0xff]);
    }

    fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    fn write_usize(&mut self, v: usize) {
        self.write_bytes(&(v as u64).to_le_bytes());
    }

    const fn finish(&self) -> u64 {
        self.0
    }
}
