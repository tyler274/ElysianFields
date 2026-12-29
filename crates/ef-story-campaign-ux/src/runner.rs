//! Story encounter runner unifying `MatchController`, adaptive `GuidanceState`,
//! and single-fire Boss Phase 2 transitions into a deterministic outcome summary.

use std::collections::BTreeMap;

use ef_arena_table_ux::Board3dBudget;
use ef_campaign_meta::WorldArc;
use ef_match_controller::{
    MatchCommand, MatchController, MatchError, MatchFormatConfig, MatchPhase,
};
use ef_mtg_deckbuilder::DeckFormat;
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::encounters::{
    BossPhaseState, BossPhaseTransitionEvent, StoryEncounterSpec, find_encounter,
    story_campaign_catalog,
};
use crate::guidance::{
    ContextualStepTip, GuidanceLevel, GuidanceState, HighlightedLegalPlay, SafeUndoOffer,
    SafeUndoReason,
};

/// Default seat ID for the human/Trailblazer player.
pub const PLAYER_SEAT_ID: PlayerId = PlayerId(1);

/// Default seat ID for the story boss opponent.
pub const BOSS_SEAT_ID: PlayerId = PlayerId(2);

/// Typed errors emitted by [`StoryEncounterSession`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StoryCampaignError {
    /// Requested encounter ID was not found in the canonical five-world catalog.
    #[error("unknown story encounter `{encounter_id}`")]
    UnknownEncounter {
        /// Missing encounter identifier.
        encounter_id: String,
    },
    /// Underlying `ef-match-controller` error.
    #[error("match controller error: {0}")]
    Match(#[from] MatchError),
}

/// Complete post-encounter summary emitted when a story duel finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterOutcome {
    /// Stable encounter identifier.
    pub encounter_id: String,
    /// Planetary world arc from `ef-campaign-meta`.
    pub world: WorldArc,
    /// Boss display name.
    pub boss_name: String,
    /// Winning seat ID.
    pub winner: PlayerId,
    /// Whether the player seat defeated the boss.
    pub player_won: bool,
    /// Experience points awarded upon completion.
    pub xp_awarded: u32,
    /// Real `ef-hsr-sets` card IDs unlocked on victory.
    pub cards_unlocked: Vec<String>,
    /// Whether Boss Phase 2 fired during the encounter.
    pub boss_phase2_triggered: bool,
    /// Captured Phase 2 transition event(s) (at most 1).
    pub phase2_events: Vec<BossPhaseTransitionEvent>,
    /// Total contextual step tips shown.
    pub tips_shown: u32,
    /// Total safe undo offers emitted.
    pub undo_offers_made: u32,
    /// Elapsed turn count.
    pub turns_elapsed: u32,
    /// Boss HP when the encounter ended.
    pub final_boss_life: i32,
    /// Player HP when the encounter ended.
    pub final_player_life: i32,
}

/// Live playable HSR story duel session wrapping `MatchController`, `GuidanceState`,
/// and single-fire Boss Phase 2 state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoryEncounterSession {
    spec: StoryEncounterSpec,
    controller: MatchController,
    guidance: GuidanceState,
    boss_phase: BossPhaseState,
    boss_effective_power_bonus: i32,
    boss_effective_toughness_bonus: i32,
    phase2_events: Vec<BossPhaseTransitionEvent>,
    boss_life: i32,
    player_life: i32,
    current_turn: u32,
    player_seat: PlayerId,
    boss_seat: PlayerId,
}

impl StoryEncounterSession {
    /// Creates and validates a new story encounter session in lobby state.
    pub fn start(
        spec: StoryEncounterSpec,
        seed: u64,
        guidance_level: GuidanceLevel,
    ) -> Result<Self, StoryCampaignError> {
        let mut decks = BTreeMap::new();
        let _ = decks.insert(PLAYER_SEAT_ID, spec.player_deck.clone());
        let _ = decks.insert(BOSS_SEAT_ID, spec.boss_deck.clone());

        let config = MatchFormatConfig {
            format: DeckFormat::HsrStoryDuel,
            best_of: 1,
            free_first_mulligan: true,
            seat_order: vec![PLAYER_SEAT_ID, BOSS_SEAT_ID],
            human_seats: vec![PLAYER_SEAT_ID],
            budget_3d: Board3dBudget::default(),
        };

        let mut names = BTreeMap::new();
        let _ = names.insert(PLAYER_SEAT_ID, "Stelle, Trailblazer".to_owned());
        let _ = names.insert(BOSS_SEAT_ID, spec.boss_name.clone());

        let controller = MatchController::new(seed, config, decks, story_campaign_catalog())?
            .with_display_names(names);

        let boss_life = spec.boss_starting_life;
        let player_life = spec.player_starting_life;

        Ok(Self {
            spec,
            controller,
            guidance: GuidanceState::new(guidance_level),
            boss_phase: BossPhaseState::Phase1,
            boss_effective_power_bonus: 0,
            boss_effective_toughness_bonus: 0,
            phase2_events: Vec::new(),
            boss_life,
            player_life,
            current_turn: 1,
            player_seat: PLAYER_SEAT_ID,
            boss_seat: BOSS_SEAT_ID,
        })
    }

    /// Starts one of the five canonical encounters by `encounter_id`.
    pub fn start_by_id(
        encounter_id: &str,
        seed: u64,
        guidance_level: GuidanceLevel,
    ) -> Result<Self, StoryCampaignError> {
        let spec =
            find_encounter(encounter_id).ok_or_else(|| StoryCampaignError::UnknownEncounter {
                encounter_id: encounter_id.to_owned(),
            })?;
        Self::start(spec, seed, guidance_level)
    }

    /// Encounter specification driving this session.
    #[must_use]
    pub const fn spec(&self) -> &StoryEncounterSpec {
        &self.spec
    }

    /// Read-only access to the underlying `MatchController`.
    #[must_use]
    pub const fn controller(&self) -> &MatchController {
        &self.controller
    }

    /// Mutable access to the underlying `MatchController`.
    pub fn controller_mut(&mut self) -> &mut MatchController {
        &mut self.controller
    }

    /// Read-only access to the adaptive [`GuidanceState`].
    #[must_use]
    pub const fn guidance(&self) -> &GuidanceState {
        &self.guidance
    }

    /// Mutable access to the adaptive [`GuidanceState`].
    pub fn guidance_mut(&mut self) -> &mut GuidanceState {
        &mut self.guidance
    }

    /// Current boss phase state (`Phase1` or `Phase2Triggered`).
    #[must_use]
    pub const fn boss_phase(&self) -> BossPhaseState {
        self.boss_phase
    }

    /// Bonus power applied to the boss (0 in Phase 1, trigger bonus in Phase 2).
    #[must_use]
    pub const fn boss_effective_power_bonus(&self) -> i32 {
        self.boss_effective_power_bonus
    }

    /// Bonus toughness applied to the boss (0 in Phase 1, trigger bonus in Phase 2).
    #[must_use]
    pub const fn boss_effective_toughness_bonus(&self) -> i32 {
        self.boss_effective_toughness_bonus
    }

    /// All emitted Phase 2 transition events (guaranteed length `<= 1`).
    #[must_use]
    pub fn phase2_events(&self) -> &[BossPhaseTransitionEvent] {
        &self.phase2_events
    }

    /// Current tracked boss HP.
    #[must_use]
    pub const fn boss_life(&self) -> i32 {
        self.boss_life
    }

    /// Current tracked player HP.
    #[must_use]
    pub const fn player_life(&self) -> i32 {
        self.player_life
    }

    /// Current turn counter.
    #[must_use]
    pub const fn current_turn(&self) -> u32 {
        self.current_turn
    }

    /// Advances the lobby through deck validation, coin flip, and opening hands into `ActiveGame`.
    pub fn enter_active_game(&mut self) -> Result<(), StoryCampaignError> {
        if self.controller.phase() == MatchPhase::Lobby
            || self.controller.phase() == MatchPhase::DeckValidation
        {
            let _ = self
                .controller
                .submit_player_command(MatchCommand::ValidateDecks)?;
        }

        if self.controller.phase() == MatchPhase::CoinFlipPlayDraw {
            let winner = self
                .controller
                .coin_flip_winner()
                .unwrap_or(self.player_seat);
            let go_first = winner == self.player_seat;
            let _ = self
                .controller
                .submit_player_command(MatchCommand::ChoosePlayOrDraw {
                    player: winner,
                    go_first,
                })?;
        }

        if self.controller.phase() == MatchPhase::LondonMulligan {
            for seat in [self.player_seat, self.boss_seat] {
                let _ = self
                    .controller
                    .submit_player_command(MatchCommand::MulliganDraw { player: seat })?;
                let _ = self
                    .controller
                    .submit_player_command(MatchCommand::KeepHand {
                        player: seat,
                        bottom_indices: Vec::new(),
                    })?;
            }
        }

        let _ = self.emit_opening_tip();
        Ok(())
    }

    /// Emits a contextual opening tip gated by the active [`GuidanceLevel`].
    pub fn emit_opening_tip(&mut self) -> Option<ContextualStepTip> {
        let encounter_title = self.spec.title.clone();
        let boss_name = self.spec.boss_name.clone();
        let hp_threshold = self.spec.boss_phase_trigger.hp_threshold;
        self.guidance.emit_step_tip(
            "Opening Main Phase",
            format!("Facing {boss_name}"),
            format!(
                "In {encounter_title}, play a land early and pressure {boss_name} toward {hp_threshold} HP to reveal Phase 2."
            ),
            "CR 305.2, CR 505.1",
            Vec::new(),
        )
    }

    /// Evaluates Boss Phase 2 transition once and never twice.
    pub fn evaluate_boss_phase_transition(
        &mut self,
        boss_hp: i32,
        turn_number: u32,
    ) -> Option<BossPhaseTransitionEvent> {
        self.boss_life = boss_hp;
        self.current_turn = turn_number.max(self.current_turn);

        if self.boss_phase == BossPhaseState::Phase2Triggered {
            return None;
        }

        let trigger = &self.spec.boss_phase_trigger;
        if !trigger.should_trigger(boss_hp, turn_number) {
            return None;
        }

        let trigger_reason = if boss_hp <= trigger.hp_threshold {
            "hp_threshold"
        } else {
            "turn_threshold"
        };

        self.boss_phase = BossPhaseState::Phase2Triggered;
        self.boss_effective_power_bonus = trigger.power_bonus;
        self.boss_effective_toughness_bonus = trigger.toughness_bonus;

        let event = BossPhaseTransitionEvent {
            encounter_id: self.spec.encounter_id.clone(),
            boss_name: self.spec.boss_name.clone(),
            phase2_title: trigger.phase2_title.clone(),
            music_track_id: trigger.music_track_id.clone(),
            vfx_cutin_cue_id: trigger.vfx_cutin_cue_id.clone(),
            power_bonus: trigger.power_bonus,
            toughness_bonus: trigger.toughness_bonus,
            granted_ability_note: trigger.granted_ability_note.clone(),
            trigger_reason: trigger_reason.to_owned(),
        };
        self.phase2_events.push(event.clone());
        Some(event)
    }

    /// Deals damage to the tracked boss HP and fires Phase 2 if crossed.
    pub fn apply_boss_damage(&mut self, amount: i32) -> Option<BossPhaseTransitionEvent> {
        let next_hp = self.boss_life.saturating_sub(amount.max(0));
        self.evaluate_boss_phase_transition(next_hp, self.current_turn)
    }

    /// Reports a recoverable player mistake and returns a [`SafeUndoOffer`] if permitted.
    pub fn report_mistake(
        &mut self,
        reason: SafeUndoReason,
        detail: &str,
        recommended_action_label: &str,
    ) -> Option<SafeUndoOffer> {
        self.guidance.evaluate_safe_undo(
            reason,
            detail,
            self.current_turn,
            recommended_action_label,
        )
    }

    /// Scores the player's currently legal actions from `MatchController`.
    #[must_use]
    pub fn highlighted_plays(&self) -> Vec<HighlightedLegalPlay> {
        let frame = self.controller.snapshot_frame(self.player_seat);
        self.guidance.score_legal_plays(&frame.legal_actions)
    }

    /// Finalizes the encounter into an [`EncounterOutcome`] summary.
    #[must_use]
    pub fn finish_encounter(&self, player_won: bool) -> EncounterOutcome {
        let (winner, xp_awarded, cards_unlocked) = if player_won {
            (
                self.player_seat,
                self.spec.xp_reward,
                self.spec.card_unlocks.clone(),
            )
        } else {
            (self.boss_seat, self.spec.xp_reward / 4, Vec::new())
        };

        EncounterOutcome {
            encounter_id: self.spec.encounter_id.clone(),
            world: self.spec.world,
            boss_name: self.spec.boss_name.clone(),
            winner,
            player_won,
            xp_awarded,
            cards_unlocked,
            boss_phase2_triggered: self.boss_phase == BossPhaseState::Phase2Triggered,
            phase2_events: self.phase2_events.clone(),
            tips_shown: self.guidance.tips_shown(),
            undo_offers_made: self.guidance.undo_offers_made(),
            turns_elapsed: self.current_turn,
            final_boss_life: self.boss_life,
            final_player_life: self.player_life,
        }
    }

    /// Runs a deterministic full showcase of this encounter through `MatchController`,
    /// contextual coaching, Boss Phase 2 transition, and victory outcome.
    pub fn play_deterministic_showcase(&mut self) -> Result<EncounterOutcome, StoryCampaignError> {
        self.enter_active_game()?;
        let _ = self.controller.step_bots(4)?;

        let threshold = self.spec.boss_phase_trigger.hp_threshold;
        self.current_turn = 2;
        let _ = self.guidance.emit_step_tip(
            "Combat",
            "Break the boss threshold",
            format!(
                "Commit attackers to push {} down to {threshold} HP or lower.",
                self.spec.boss_name
            ),
            "CR 508.1",
            Vec::new(),
        );
        let _ = self.report_mistake(
            SafeUndoReason::WrongManaColorTapped,
            "Auto-tap spent off-color mana before casting your signature card.",
            "Re-tap matching land",
        );

        let damage_to_phase2 = self.boss_life.saturating_sub(threshold).max(1);
        let _ = self.apply_boss_damage(damage_to_phase2);
        self.current_turn = 3;
        let _ = self.evaluate_boss_phase_transition(self.boss_life.saturating_sub(4), 3);
        let _ = self.apply_boss_damage(self.boss_life);

        Ok(self.finish_encounter(true))
    }
}
