//! Deterministic Best-of-3 sideboarding controller and match state machine.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::companion::{CompanionCheckResult, CompanionKind, check_companion};
use crate::digest::json_digest;
use crate::error::SideboardError;
use crate::legality::{LegalityConfig, LegalityReport, diff_against_registered, validate_deck};
use crate::types::{
    Bo3Phase, CardMeta, DeckDiffReport, DeckPool, GameOutcomeKind, GameResult, MatchScoreSnapshot,
    PlayDrawChoice, SeatId, SideboardEvent, SideboardOp,
};

/// Default sideboard countdown duration in seconds.
pub const SIDEBOARD_TIMER_SECS: u64 = 120;
/// Default sideboard countdown duration in milliseconds.
pub const SIDEBOARD_TIMER_MS: u64 = SIDEBOARD_TIMER_SECS * 1000;

/// Per-seat sideboard editing state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatSideboardState {
    /// Registered Game-1 decklist (immutable SSOT for conservation and revert checks).
    pub registered: DeckPool,
    /// Active working decklist being edited between games.
    pub current: DeckPool,
    /// Undo history of reversible edits for the current sideboarding window.
    pub undo_stack: Vec<SideboardOp>,
    /// Whether this seat has locked in its submission for the upcoming game.
    pub submitted: bool,
    /// Whether this seat's submission was auto-locked by timer expiry.
    pub auto_submitted: bool,
    /// Whether timer expiry forced a revert to the registered Game-1 list.
    pub reverted_on_timeout: bool,
}

impl SeatSideboardState {
    /// Initializes a seat from its registered Game-1 decklist.
    #[must_use]
    pub fn new(registered: DeckPool) -> Self {
        let current = registered.clone();
        Self {
            registered,
            current,
            undo_stack: Vec::new(),
            submitted: false,
            auto_submitted: false,
            reverted_on_timeout: false,
        }
    }

    fn reset_submission_flags(&mut self) {
        self.submitted = false;
        self.auto_submitted = false;
        self.reverted_on_timeout = false;
        self.undo_stack.clear();
    }
}

/// Deterministic controller coordinating Best-of-3 sideboarding, legality and companion
/// re-validation, the 120s countdown timer with auto-submit, loser Play/Draw selection,
/// and Game 1/2/3 match scoring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bo3SideboardController {
    /// Format legality configuration.
    pub config: LegalityConfig,
    /// Card metadata catalog covering all registered cards for both seats.
    pub catalog: BTreeMap<String, CardMeta>,
    /// Sideboard state keyed by seat (`SeatA`, `SeatB`).
    pub seats: BTreeMap<SeatId, SeatSideboardState>,
    /// Current Bo3 state-machine phase.
    pub phase: Bo3Phase,
    /// Configured countdown timer duration per sideboarding phase (default 120_000 ms).
    pub timer_duration_ms: u64,
    /// Remaining milliseconds on the current sideboarding countdown timer.
    pub timer_remaining_ms: u64,
    /// Seat that won the opening die roll (chooses Play/Draw for Game 1 and after a Game 1 draw).
    pub game1_chooser: SeatId,
    /// Seat that made the Play/Draw decision for the most recently started game.
    pub last_play_draw_chooser: SeatId,
    /// Seat that started the active/most recent game.
    pub active_starting_player: Option<SeatId>,
    /// Current or upcoming game number (1-indexed).
    pub current_game: u8,
    /// Recorded wins for `SeatA`.
    pub wins_seat_a: u8,
    /// Recorded wins for `SeatB`.
    pub wins_seat_b: u8,
    /// Recorded drawn games.
    pub draws: u8,
    /// Complete ordered history of finished games.
    pub games: Vec<GameResult>,
    /// Ordered deterministic event log emitted across the match lifecycle.
    pub event_log: Vec<SideboardEvent>,
}

impl Bo3SideboardController {
    /// Creates a new Best-of-3 controller positioned at Game 1 `PlayDrawChoice`
    /// with both seats initialized to their registered Game-1 decklists.
    #[must_use]
    pub fn new(
        seat_a_registered: DeckPool,
        seat_b_registered: DeckPool,
        catalog: BTreeMap<String, CardMeta>,
        game1_chooser: SeatId,
    ) -> Self {
        let mut seats = BTreeMap::new();
        seats.insert(SeatId::SeatA, SeatSideboardState::new(seat_a_registered));
        seats.insert(SeatId::SeatB, SeatSideboardState::new(seat_b_registered));
        Self {
            config: LegalityConfig::default(),
            catalog,
            seats,
            phase: Bo3Phase::PlayDrawChoice {
                upcoming_game: 1,
                chooser: game1_chooser,
            },
            timer_duration_ms: SIDEBOARD_TIMER_MS,
            timer_remaining_ms: SIDEBOARD_TIMER_MS,
            game1_chooser,
            last_play_draw_chooser: game1_chooser,
            active_starting_player: None,
            current_game: 1,
            wins_seat_a: 0,
            wins_seat_b: 0,
            draws: 0,
            games: Vec::new(),
            event_log: vec![SideboardEvent::PlayDrawRequested {
                upcoming_game: 1,
                chooser: game1_chooser,
            }],
        }
    }

    /// Creates a controller with custom legality limits and countdown duration.
    #[must_use]
    pub const fn with_config(mut self, config: LegalityConfig, timer_duration_ms: u64) -> Self {
        self.config = config;
        self.timer_duration_ms = timer_duration_ms;
        self.timer_remaining_ms = timer_duration_ms;
        self
    }

    /// Returns a reference to a seat's sideboard state.
    ///
    /// # Panics
    /// Cannot panic when constructed via [`Self::new`], which inserts both seats.
    #[must_use]
    pub fn seat(&self, seat: SeatId) -> &SeatSideboardState {
        self.seats
            .get(&seat)
            .expect("Bo3SideboardController always initializes both seats")
    }

    fn seat_mut(&mut self, seat: SeatId) -> &mut SeatSideboardState {
        self.seats
            .get_mut(&seat)
            .expect("Bo3SideboardController always initializes both seats")
    }

    fn ensure_editable(&self, seat: SeatId) -> Result<(), SideboardError> {
        match self.phase {
            Bo3Phase::Sideboarding { .. } => {
                if self.seat(seat).submitted {
                    return Err(SideboardError::SeatAlreadySubmitted(seat));
                }
                Ok(())
            }
            other => Err(SideboardError::NotSideboardingPhase(other)),
        }
    }

    fn validate_card_name(&self, card: &str) -> Result<String, SideboardError> {
        let trimmed = card.trim();
        if trimmed.is_empty() {
            return Err(SideboardError::EmptyCardName);
        }
        if !self.catalog.contains_key(trimmed) {
            return Err(SideboardError::UnknownCard(trimmed.to_owned()));
        }
        Ok(trimmed.to_owned())
    }

    /// Moves `count` copies of `card` from sideboard to mainboard for `seat`.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if not sideboarding, already submitted, count is 0,
    /// card is unknown, or sideboard lacks enough copies.
    pub fn swap_in(
        &mut self,
        seat: SeatId,
        card: &str,
        count: u32,
    ) -> Result<SideboardEvent, SideboardError> {
        self.ensure_editable(seat)?;
        if count == 0 {
            return Err(SideboardError::ZeroSwapCount);
        }
        let card_name = self.validate_card_name(card)?;
        let state = self.seat_mut(seat);
        move_cards(
            &mut state.current.sideboard,
            &mut state.current.mainboard,
            &card_name,
            count,
            "sideboard",
        )?;
        let op = SideboardOp::SwapIn {
            card: card_name,
            count,
        };
        state.undo_stack.push(op.clone());
        let event = SideboardEvent::TransactionApplied { seat, op };
        self.event_log.push(event.clone());
        Ok(event)
    }

    /// Moves `count` copies of `card` from mainboard to sideboard for `seat`.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if not sideboarding, already submitted, count is 0,
    /// card is unknown, or mainboard lacks enough copies.
    pub fn swap_out(
        &mut self,
        seat: SeatId,
        card: &str,
        count: u32,
    ) -> Result<SideboardEvent, SideboardError> {
        self.ensure_editable(seat)?;
        if count == 0 {
            return Err(SideboardError::ZeroSwapCount);
        }
        let card_name = self.validate_card_name(card)?;
        let state = self.seat_mut(seat);
        move_cards(
            &mut state.current.mainboard,
            &mut state.current.sideboard,
            &card_name,
            count,
            "mainboard",
        )?;
        let op = SideboardOp::SwapOut {
            card: card_name,
            count,
        };
        state.undo_stack.push(op.clone());
        let event = SideboardEvent::TransactionApplied { seat, op };
        self.event_log.push(event.clone());
        Ok(event)
    }

    /// Atomically swaps `count` copies of `out_card` from mainboard to sideboard and
    /// `count` copies of `in_card` from sideboard to mainboard.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if validation fails on either leg; state is untouched on error.
    pub fn swap_pair(
        &mut self,
        seat: SeatId,
        out_card: &str,
        in_card: &str,
        count: u32,
    ) -> Result<SideboardEvent, SideboardError> {
        self.ensure_editable(seat)?;
        if count == 0 {
            return Err(SideboardError::ZeroSwapCount);
        }
        let out_name = self.validate_card_name(out_card)?;
        let in_name = self.validate_card_name(in_card)?;
        if out_name == in_name {
            return Err(SideboardError::IdenticalSwapPair(out_name));
        }

        let state = self.seat_mut(seat);
        let out_avail = state.current.mainboard.get(&out_name).copied().unwrap_or(0);
        if out_avail < count {
            return Err(SideboardError::InsufficientCopies {
                card: out_name,
                zone: "mainboard",
                requested: count,
                available: out_avail,
            });
        }
        let in_avail = state.current.sideboard.get(&in_name).copied().unwrap_or(0);
        if in_avail < count {
            return Err(SideboardError::InsufficientCopies {
                card: in_name,
                zone: "sideboard",
                requested: count,
                available: in_avail,
            });
        }

        apply_move(
            &mut state.current.mainboard,
            &mut state.current.sideboard,
            &out_name,
            count,
        );
        apply_move(
            &mut state.current.sideboard,
            &mut state.current.mainboard,
            &in_name,
            count,
        );

        let op = SideboardOp::SwapPair {
            out_card: out_name,
            in_card: in_name,
            count,
        };
        state.undo_stack.push(op.clone());
        let event = SideboardEvent::TransactionApplied { seat, op };
        self.event_log.push(event.clone());
        Ok(event)
    }

    /// Declares or clears a seat's Companion for the upcoming game.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if the card is not a recognized Companion or not in the sideboard.
    pub fn set_companion(
        &mut self,
        seat: SeatId,
        companion: Option<&str>,
    ) -> Result<SideboardEvent, SideboardError> {
        self.ensure_editable(seat)?;
        let next = match companion {
            None => None,
            Some(name) => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return Err(SideboardError::EmptyCardName);
                }
                let kind = CompanionKind::from_card_name(trimmed)
                    .ok_or_else(|| SideboardError::NotACompanion(trimmed.to_owned()))?;
                let canon = kind.card_name().to_owned();
                let count = self
                    .seat(seat)
                    .current
                    .sideboard
                    .get(&canon)
                    .copied()
                    .unwrap_or(0);
                if count == 0 {
                    return Err(SideboardError::CompanionNotInSideboard(canon));
                }
                Some(canon)
            }
        };

        let state = self.seat_mut(seat);
        let previous = std::mem::replace(&mut state.current.companion, next.clone());
        let op = SideboardOp::SetCompanion { previous, next };
        state.undo_stack.push(op.clone());
        let event = SideboardEvent::TransactionApplied { seat, op };
        self.event_log.push(event.clone());
        Ok(event)
    }

    /// Undoes the most recent sideboard edit for `seat`.
    ///
    /// # Errors
    /// Returns [`SideboardError::NothingToUndo`] when the seat has no edits to revert.
    pub fn undo(&mut self, seat: SeatId) -> Result<SideboardEvent, SideboardError> {
        self.ensure_editable(seat)?;
        let state = self.seat_mut(seat);
        let op = state
            .undo_stack
            .pop()
            .ok_or(SideboardError::NothingToUndo(seat))?;

        match &op {
            SideboardOp::SwapIn { card, count } => {
                apply_move(
                    &mut state.current.mainboard,
                    &mut state.current.sideboard,
                    card,
                    *count,
                );
            }
            SideboardOp::SwapOut { card, count } => {
                apply_move(
                    &mut state.current.sideboard,
                    &mut state.current.mainboard,
                    card,
                    *count,
                );
            }
            SideboardOp::SwapPair {
                out_card,
                in_card,
                count,
            } => {
                apply_move(
                    &mut state.current.mainboard,
                    &mut state.current.sideboard,
                    in_card,
                    *count,
                );
                apply_move(
                    &mut state.current.sideboard,
                    &mut state.current.mainboard,
                    out_card,
                    *count,
                );
            }
            SideboardOp::SetCompanion { previous, .. } => {
                state.current.companion.clone_from(previous);
            }
            SideboardOp::RestoreSnapshot { previous } => {
                state.current = previous.clone();
            }
        }

        let event = SideboardEvent::TransactionUndone { seat, reverted: op };
        self.event_log.push(event.clone());
        Ok(event)
    }

    /// Resets `seat`'s working list back to its registered Game-1 decklist, saving the
    /// prior working list onto the undo stack so a reset can be undone before submission.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if not sideboarding or already submitted.
    pub fn reset_to_registered(&mut self, seat: SeatId) -> Result<SideboardEvent, SideboardError> {
        self.ensure_editable(seat)?;
        let state = self.seat_mut(seat);
        let previous = state.current.clone();
        state.current = state.registered.clone();
        state
            .undo_stack
            .push(SideboardOp::RestoreSnapshot { previous });
        let event = SideboardEvent::ResetToRegistered { seat };
        self.event_log.push(event.clone());
        Ok(event)
    }

    /// Validates a seat's current working decklist against format limits, multiset conservation,
    /// and its declared companion predicate.
    #[must_use]
    pub fn check_legality(&self, seat: SeatId) -> LegalityReport {
        let state = self.seat(seat);
        validate_deck(
            &state.registered,
            &state.current,
            &self.catalog,
            self.config,
        )
    }

    /// Evaluates whether a seat's current mainboard and sideboard would satisfy a candidate companion.
    #[must_use]
    pub fn preview_companion(
        &self,
        seat: SeatId,
        candidate: CompanionKind,
    ) -> CompanionCheckResult {
        check_companion(
            candidate,
            &self.seat(seat).current,
            &self.catalog,
            self.config.min_mainboard_size,
        )
    }

    /// Compares a seat's current list against its registered Game-1 list for Game-2/3 revert auditing.
    #[must_use]
    pub fn verify_revert_to_game1(&self, seat: SeatId) -> DeckDiffReport {
        let state = self.seat(seat);
        diff_against_registered(&state.registered, &state.current)
    }

    /// Manually submits a seat's current decklist for the upcoming game.
    /// Fails closed if any legality or companion violation exists.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if not sideboarding, already submitted, or illegal.
    pub fn submit(&mut self, seat: SeatId) -> Result<Vec<SideboardEvent>, SideboardError> {
        let upcoming_game = match self.phase {
            Bo3Phase::Sideboarding { upcoming_game } => upcoming_game,
            other => return Err(SideboardError::NotSideboardingPhase(other)),
        };
        if self.seat(seat).submitted {
            return Err(SideboardError::SeatAlreadySubmitted(seat));
        }

        let report = self.check_legality(seat);
        if !report.is_legal {
            return Err(SideboardError::IllegalDeck {
                seat,
                issues: report.issues,
            });
        }

        let state = self.seat_mut(seat);
        state.submitted = true;
        state.auto_submitted = false;
        state.reverted_on_timeout = false;

        let mut emitted = vec![SideboardEvent::Submitted {
            seat,
            game_number: upcoming_game,
        }];
        self.event_log.extend(emitted.iter().cloned());

        if let Some(transition) = self.maybe_advance_to_play_draw(upcoming_game) {
            self.event_log.push(transition.clone());
            emitted.push(transition);
        }

        Ok(emitted)
    }

    /// Advances the deterministic sideboard countdown timer by `delta_ms`.
    /// When the timer hits 0, every unsubmitted seat is automatically submitted
    /// (reverting to its registered Game-1 list if its working list is illegal).
    pub fn tick(&mut self, delta_ms: u64) -> Vec<SideboardEvent> {
        let upcoming_game = match self.phase {
            Bo3Phase::Sideboarding { upcoming_game } => upcoming_game,
            _ => return Vec::new(),
        };

        self.timer_remaining_ms = self.timer_remaining_ms.saturating_sub(delta_ms);
        if self.timer_remaining_ms > 0 {
            return Vec::new();
        }

        let mut emitted = Vec::new();
        for seat in SeatId::all() {
            if self.seat(seat).submitted {
                continue;
            }
            let report = self.check_legality(seat);
            let (reverted, reason) = if report.is_legal {
                (
                    false,
                    "Timer expired; submitted legal working decklist".to_owned(),
                )
            } else {
                let issue_count = report.issues.len();
                let state = self.seat_mut(seat);
                state.current = state.registered.clone();
                (
                    true,
                    format!(
                        "Timer expired with {issue_count} legality issue(s); reverted to registered Game-1 list"
                    ),
                )
            };

            let state = self.seat_mut(seat);
            state.submitted = true;
            state.auto_submitted = true;
            state.reverted_on_timeout = reverted;

            let event = SideboardEvent::AutoSubmitted {
                seat,
                game_number: upcoming_game,
                reverted_to_registered: reverted,
                reason,
            };
            self.event_log.push(event.clone());
            emitted.push(event);
        }

        if let Some(transition) = self.maybe_advance_to_play_draw(upcoming_game) {
            self.event_log.push(transition.clone());
            emitted.push(transition);
        }

        emitted
    }

    fn maybe_advance_to_play_draw(&mut self, upcoming_game: u8) -> Option<SideboardEvent> {
        let both_submitted = SeatId::all()
            .into_iter()
            .all(|seat| self.seat(seat).submitted);
        if !both_submitted {
            return None;
        }
        let chooser = self.next_play_draw_chooser();
        self.phase = Bo3Phase::PlayDrawChoice {
            upcoming_game,
            chooser,
        };
        Some(SideboardEvent::PlayDrawRequested {
            upcoming_game,
            chooser,
        })
    }

    fn next_play_draw_chooser(&self) -> SeatId {
        match self.games.last() {
            None => self.game1_chooser,
            Some(last) => match last.outcome {
                GameOutcomeKind::Win { winner } => winner.opponent(),
                GameOutcomeKind::Draw => self.last_play_draw_chooser,
            },
        }
    }

    /// Records the authorized seat's Play or Draw selection for the upcoming game.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if not in `PlayDrawChoice` or if the wrong seat calls it.
    pub fn choose_play_or_draw(
        &mut self,
        seat: SeatId,
        choice: PlayDrawChoice,
    ) -> Result<SideboardEvent, SideboardError> {
        let (upcoming_game, expected) = match self.phase {
            Bo3Phase::PlayDrawChoice {
                upcoming_game,
                chooser,
            } => (upcoming_game, chooser),
            other => return Err(SideboardError::NotPlayDrawPhase(other)),
        };

        if seat != expected {
            return Err(SideboardError::NotPlayDrawChooser {
                actual: seat,
                expected,
            });
        }

        let starting_player = match choice {
            PlayDrawChoice::Play => seat,
            PlayDrawChoice::Draw => seat.opponent(),
        };

        self.last_play_draw_chooser = seat;
        self.active_starting_player = Some(starting_player);
        self.phase = Bo3Phase::ReadyToPlayGame {
            game_number: upcoming_game,
            starting_player,
        };

        let event = SideboardEvent::PlayDrawChosen {
            game_number: upcoming_game,
            chooser: seat,
            choice,
            starting_player,
        };
        self.event_log.push(event.clone());
        Ok(event)
    }

    /// Records the outcome of the active game and either completes the match (first to 2 wins)
    /// or opens the 120s sideboarding phase for the next game.
    ///
    /// # Errors
    /// Returns [`SideboardError`] if no game is currently ready to play or the match is complete.
    pub fn record_game_result(
        &mut self,
        outcome: GameOutcomeKind,
        turns: u32,
        reason: impl Into<String>,
    ) -> Result<Vec<SideboardEvent>, SideboardError> {
        let (game_number, starting_player) = match self.phase {
            Bo3Phase::ReadyToPlayGame {
                game_number,
                starting_player,
            } => (game_number, starting_player),
            Bo3Phase::MatchComplete { .. } => return Err(SideboardError::MatchComplete),
            other => return Err(SideboardError::NotReadyToPlayPhase(other)),
        };

        match outcome {
            GameOutcomeKind::Win {
                winner: SeatId::SeatA,
            } => self.wins_seat_a = self.wins_seat_a.saturating_add(1),
            GameOutcomeKind::Win {
                winner: SeatId::SeatB,
            } => self.wins_seat_b = self.wins_seat_b.saturating_add(1),
            GameOutcomeKind::Draw => self.draws = self.draws.saturating_add(1),
        }

        let result = GameResult {
            game_number,
            outcome,
            starting_player,
            turns,
            reason: reason.into(),
        };
        self.games.push(result.clone());

        let mut emitted = vec![SideboardEvent::GameRecorded {
            result,
            wins_seat_a: self.wins_seat_a,
            wins_seat_b: self.wins_seat_b,
            draws: self.draws,
        }];

        if self.wins_seat_a >= 2 {
            self.phase = Bo3Phase::MatchComplete {
                winner: SeatId::SeatA,
            };
            emitted.push(SideboardEvent::MatchCompleted {
                winner: SeatId::SeatA,
                wins_seat_a: self.wins_seat_a,
                wins_seat_b: self.wins_seat_b,
                draws: self.draws,
            });
        } else if self.wins_seat_b >= 2 {
            self.phase = Bo3Phase::MatchComplete {
                winner: SeatId::SeatB,
            };
            emitted.push(SideboardEvent::MatchCompleted {
                winner: SeatId::SeatB,
                wins_seat_a: self.wins_seat_a,
                wins_seat_b: self.wins_seat_b,
                draws: self.draws,
            });
        } else {
            let upcoming_game = game_number.saturating_add(1);
            self.current_game = upcoming_game;
            self.timer_remaining_ms = self.timer_duration_ms;
            for seat in SeatId::all() {
                self.seat_mut(seat).reset_submission_flags();
            }
            self.phase = Bo3Phase::Sideboarding { upcoming_game };
            emitted.push(SideboardEvent::SideboardingOpened {
                upcoming_game,
                timer_ms: self.timer_duration_ms,
            });
        }

        self.event_log.extend(emitted.iter().cloned());
        Ok(emitted)
    }

    /// Reverts both seats to their registered Game-1 decklists for post-match cleanup.
    pub fn revert_all_to_registered(&mut self) {
        for seat in SeatId::all() {
            let state = self.seat_mut(seat);
            state.current = state.registered.clone();
            state.undo_stack.clear();
        }
    }

    /// Formats the remaining sideboard countdown as `MM:SS` (rounding up any partial second).
    #[must_use]
    pub fn formatted_timer(&self) -> String {
        let total_secs = self.timer_remaining_ms.div_ceil(1000);
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        format!("{mins:02}:{secs:02}")
    }

    /// Returns a compact scoreboard snapshot.
    #[must_use]
    pub fn match_score(&self) -> MatchScoreSnapshot {
        MatchScoreSnapshot {
            wins_seat_a: self.wins_seat_a,
            wins_seat_b: self.wins_seat_b,
            draws: self.draws,
            current_game: self.current_game,
            phase: self.phase,
            timer_remaining_ms: self.timer_remaining_ms,
            games: self.games.clone(),
        }
    }

    /// Formats a compact human-readable Bo3 match banner.
    #[must_use]
    pub fn score_banner(&self) -> String {
        let score = if self.draws > 0 {
            format!("{}-{}-{}", self.wins_seat_a, self.wins_seat_b, self.draws)
        } else {
            format!("{}-{}", self.wins_seat_a, self.wins_seat_b)
        };
        match self.phase {
            Bo3Phase::Sideboarding { upcoming_game } => {
                format!(
                    "Bo3 {score} | Game {upcoming_game} Sideboarding | {}",
                    self.formatted_timer()
                )
            }
            Bo3Phase::PlayDrawChoice {
                upcoming_game,
                chooser,
            } => {
                format!("Bo3 {score} | Game {upcoming_game} Play/Draw ({chooser})")
            }
            Bo3Phase::ReadyToPlayGame {
                game_number,
                starting_player,
            } => {
                format!("Bo3 {score} | Game {game_number} Ready ({starting_player} on the Play)")
            }
            Bo3Phase::MatchComplete { winner } => {
                format!("Bo3 {score} | Match Complete ({winner} Wins)")
            }
        }
    }

    /// Serializes the controller losslessly to canonical JSON.
    ///
    /// # Errors
    /// Returns [`SideboardError::Json`] if serialization fails.
    pub fn to_json(&self) -> Result<String, SideboardError> {
        serde_json::to_string_pretty(self).map_err(|err| SideboardError::Json(err.to_string()))
    }

    /// Deserializes a controller losslessly from JSON.
    ///
    /// # Errors
    /// Returns [`SideboardError::Json`] if deserialization fails.
    pub fn from_json(json: &str) -> Result<Self, SideboardError> {
        serde_json::from_str(json).map_err(|err| SideboardError::Json(err.to_string()))
    }

    /// Computes a deterministic lowercase 16-hex-char FNV-1a 64-bit digest of the controller state.
    #[must_use]
    pub fn state_digest(&self) -> String {
        json_digest(self)
    }
}

fn move_cards(
    from: &mut BTreeMap<String, u32>,
    to: &mut BTreeMap<String, u32>,
    card: &str,
    count: u32,
    zone: &'static str,
) -> Result<(), SideboardError> {
    let available = from.get(card).copied().unwrap_or(0);
    if available < count {
        return Err(SideboardError::InsufficientCopies {
            card: card.to_owned(),
            zone,
            requested: count,
            available,
        });
    }
    apply_move(from, to, card, count);
    Ok(())
}

fn apply_move(
    from: &mut BTreeMap<String, u32>,
    to: &mut BTreeMap<String, u32>,
    card: &str,
    count: u32,
) {
    let remaining = from.get(card).copied().unwrap_or(0).saturating_sub(count);
    if remaining == 0 {
        let _ = from.remove(card);
    } else {
        let _ = from.insert(card.to_owned(), remaining);
    }
    let entry = to.entry(card.to_owned()).or_insert(0);
    *entry = entry.saturating_add(count);
}
