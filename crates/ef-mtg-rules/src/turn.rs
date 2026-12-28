//! Turn structure (CR 500-514), APNAP turn order, and priority passing (CR 117).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::PlayerId;

/// Steps within the Beginning phase (CR 501-504).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeginningStep {
    /// Untap step (CR 502).
    Untap,
    /// Upkeep step (CR 503).
    Upkeep,
    /// Draw step (CR 504).
    Draw,
}

/// Steps within the Combat phase (CR 506-511).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatStep {
    /// Beginning of combat step (CR 507).
    BeginningOfCombat,
    /// Declare attackers step (CR 508).
    DeclareAttackers,
    /// Declare blockers step (CR 509).
    DeclareBlockers,
    /// Combat damage step (CR 510).
    CombatDamage,
    /// End of combat step (CR 511).
    EndOfCombat,
}

/// Steps within the Ending phase (CR 512-514).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndingStep {
    /// End step (CR 513).
    End,
    /// Cleanup step (CR 514).
    Cleanup,
}

/// Exact turn phases and steps in CR 500-514 sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Beginning phase (CR 501).
    Beginning(BeginningStep),
    /// Precombat main phase (CR 505).
    PrecombatMain,
    /// Combat phase (CR 506).
    Combat(CombatStep),
    /// Postcombat main phase (CR 505).
    PostcombatMain,
    /// Ending phase (CR 512).
    Ending(EndingStep),
}

/// Alias highlighting that [`Phase`] represents every discrete step or step-less phase.
pub type StepOrPhase = Phase;

impl Phase {
    /// Canonical sequence of all 12 steps and phases in one normal turn (CR 500-514).
    pub const ALL_IN_ORDER: [Self; 12] = [
        Self::Beginning(BeginningStep::Untap),
        Self::Beginning(BeginningStep::Upkeep),
        Self::Beginning(BeginningStep::Draw),
        Self::PrecombatMain,
        Self::Combat(CombatStep::BeginningOfCombat),
        Self::Combat(CombatStep::DeclareAttackers),
        Self::Combat(CombatStep::DeclareBlockers),
        Self::Combat(CombatStep::CombatDamage),
        Self::Combat(CombatStep::EndOfCombat),
        Self::PostcombatMain,
        Self::Ending(EndingStep::End),
        Self::Ending(EndingStep::Cleanup),
    ];

    /// Advances to the next step or phase, reporting whether a new turn begins.
    #[must_use]
    pub const fn next_step(&self) -> (StepOrPhase, bool) {
        match self {
            Self::Beginning(BeginningStep::Untap) => {
                (Self::Beginning(BeginningStep::Upkeep), false)
            }
            Self::Beginning(BeginningStep::Upkeep) => (Self::Beginning(BeginningStep::Draw), false),
            Self::Beginning(BeginningStep::Draw) => (Self::PrecombatMain, false),
            Self::PrecombatMain => (Self::Combat(CombatStep::BeginningOfCombat), false),
            Self::Combat(CombatStep::BeginningOfCombat) => {
                (Self::Combat(CombatStep::DeclareAttackers), false)
            }
            Self::Combat(CombatStep::DeclareAttackers) => {
                (Self::Combat(CombatStep::DeclareBlockers), false)
            }
            Self::Combat(CombatStep::DeclareBlockers) => {
                (Self::Combat(CombatStep::CombatDamage), false)
            }
            Self::Combat(CombatStep::CombatDamage) => {
                (Self::Combat(CombatStep::EndOfCombat), false)
            }
            Self::Combat(CombatStep::EndOfCombat) => (Self::PostcombatMain, false),
            Self::PostcombatMain => (Self::Ending(EndingStep::End), false),
            Self::Ending(EndingStep::End) => (Self::Ending(EndingStep::Cleanup), false),
            Self::Ending(EndingStep::Cleanup) => (Self::Beginning(BeginningStep::Untap), true),
        }
    }

    /// Returns `true` if players normally receive priority in this step/phase (CR 502.4, CR 514.3).
    #[must_use]
    pub const fn grants_normal_priority(self) -> bool {
        !matches!(
            self,
            Self::Beginning(BeginningStep::Untap) | Self::Ending(EndingStep::Cleanup)
        )
    }
}

/// Errors encountered when constructing a [`TurnOrder`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TurnOrderError {
    /// Fewer than two players were supplied.
    #[error("at least two players are required, got {count}")]
    TooFewPlayers {
        /// Number of players provided.
        count: usize,
    },
    /// Duplicate player identifier appeared in seating order.
    #[error("duplicate player id in turn order: {player}")]
    DuplicatePlayer {
        /// Duplicate player identifier.
        player: PlayerId,
    },
}

/// Tracks seat order, active player, turn counter, and eliminated players (CR 103.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnOrder {
    players: Vec<PlayerId>,
    active_index: usize,
    turn_number: u32,
    eliminated: BTreeSet<PlayerId>,
}

impl TurnOrder {
    /// Creates a new turn order beginning with `players[0]` on turn 1.
    pub fn new(players: Vec<PlayerId>) -> Result<Self, TurnOrderError> {
        if players.len() < 2 {
            return Err(TurnOrderError::TooFewPlayers {
                count: players.len(),
            });
        }
        let mut seen = BTreeSet::new();
        for &player in &players {
            if !seen.insert(player) {
                return Err(TurnOrderError::DuplicatePlayer { player });
            }
        }
        Ok(Self {
            players,
            active_index: 0,
            turn_number: 1,
            eliminated: BTreeSet::new(),
        })
    }

    /// Current active player.
    #[must_use]
    pub fn active_player(&self) -> PlayerId {
        self.players[self.active_index]
    }

    /// Current 1-based turn number.
    #[must_use]
    pub const fn turn_number(&self) -> u32 {
        self.turn_number
    }

    /// Fixed seating order of all players originally in the game.
    #[must_use]
    pub fn seat_order(&self) -> &[PlayerId] {
        &self.players
    }

    /// Marks `player` as eliminated so subsequent turns and priority skip them.
    pub fn mark_eliminated(&mut self, player: PlayerId) {
        let _ = self.eliminated.insert(player);
    }

    /// Returns `true` if `player` has been eliminated.
    #[must_use]
    pub fn is_eliminated(&self, player: PlayerId) -> bool {
        self.eliminated.contains(&player)
    }

    /// Remaining non-eliminated players in APNAP order starting with the active player.
    #[must_use]
    pub fn apnap_order(&self) -> Vec<PlayerId> {
        let len = self.players.len();
        if len == 0 {
            return Vec::new();
        }
        (0..len)
            .map(|offset| self.players[(self.active_index + offset) % len])
            .filter(|player| !self.eliminated.contains(player))
            .collect()
    }

    /// Advances to the next non-eliminated player's turn and increments `turn_number`.
    ///
    /// Returns `None` if all players have been eliminated.
    pub fn advance_turn(&mut self) -> Option<PlayerId> {
        let len = self.players.len();
        if len == 0 {
            return None;
        }
        for offset in 1..=len {
            let candidate_index = (self.active_index + offset) % len;
            let candidate = self.players[candidate_index];
            if !self.eliminated.contains(&candidate) {
                self.active_index = candidate_index;
                self.turn_number = self.turn_number.saturating_add(1);
                return Some(candidate);
            }
        }
        None
    }
}

/// Outcome of the current priority holder passing priority (CR 117.3d, CR 117.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityOutcome {
    /// Priority passes to the next player in APNAP order.
    NextPlayer(PlayerId),
    /// All active players passed in succession; resolve top of stack or advance step.
    ResolveTopOrAdvanceStep,
}

/// Tracks who currently holds priority and consecutive passes since the last action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PriorityState {
    holder: Option<PlayerId>,
    consecutive_passes: usize,
}

impl PriorityState {
    /// Creates a priority tracker with no current holder.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            holder: None,
            consecutive_passes: 0,
        }
    }

    /// Current player holding priority, if any.
    #[must_use]
    pub const fn holder(&self) -> Option<PlayerId> {
        self.holder
    }

    /// Number of consecutive passes since the last action or priority grant.
    #[must_use]
    pub const fn consecutive_passes(&self) -> usize {
        self.consecutive_passes
    }

    /// Grants priority to the active player and resets the consecutive pass counter.
    pub fn grant_to_active(&mut self, active_player: PlayerId) {
        self.holder = Some(active_player);
        self.consecutive_passes = 0;
    }

    /// Resets the consecutive pass counter after a player casts a spell or activates an ability.
    pub fn record_action(&mut self) {
        self.consecutive_passes = 0;
    }

    /// Advances priority along `apnap_order` when the current holder passes.
    pub fn pass_priority(&mut self, apnap_order: &[PlayerId]) -> PriorityOutcome {
        if apnap_order.is_empty() {
            self.holder = None;
            self.consecutive_passes = 0;
            return PriorityOutcome::ResolveTopOrAdvanceStep;
        }

        let current_idx = self
            .holder
            .and_then(|current| apnap_order.iter().position(|&p| p == current))
            .unwrap_or(0);

        self.consecutive_passes = self.consecutive_passes.saturating_add(1);
        if self.consecutive_passes >= apnap_order.len() {
            self.holder = None;
            self.consecutive_passes = 0;
            return PriorityOutcome::ResolveTopOrAdvanceStep;
        }

        let next = apnap_order[(current_idx + 1) % apnap_order.len()];
        self.holder = Some(next);
        PriorityOutcome::NextPlayer(next)
    }
}

/// Hard cap on pending LIFO extra turns (CR 500.7).
pub const MAX_EXTRA_TURNS: usize = 64;

/// Deterministic LIFO Extra Turn scheduler (CR 500.7: most recently created extra turn first).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraTurnQueue {
    stack: Vec<PlayerId>,
}

impl ExtraTurnQueue {
    /// Creates an empty extra-turn queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of queued extra turns awaiting execution.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.stack.len()
    }

    /// Schedules an extra turn for `player` on top of the LIFO stack.
    ///
    /// Returns `false` if the queue has reached `MAX_EXTRA_TURNS`.
    pub fn schedule_extra_turn(&mut self, player: PlayerId) -> bool {
        if self.stack.len() >= MAX_EXTRA_TURNS {
            return false;
        }
        self.stack.push(player);
        true
    }

    /// Returns the player who takes the next turn: pops the most recently scheduled extra
    /// turn if present, otherwise returns `normal_next`.
    pub fn next_turn_player(&mut self, normal_next: PlayerId) -> PlayerId {
        self.stack.pop().unwrap_or(normal_next)
    }

    /// Removes all queued extra turns belonging to an eliminated player.
    pub fn remove_player(&mut self, player: PlayerId) {
        self.stack.retain(|&p| p != player);
    }

    /// Clears all pending extra turns.
    pub fn clear(&mut self) {
        self.stack.clear();
    }
}

/// Hard cap on nested turn-control overrides per player (CR 718).
pub const MAX_TURN_CONTROLLERS: usize = 32;

/// Single CR 718 turn-control override entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnControlOverride {
    pub target_player: PlayerId,
    pub controller: PlayerId,
}

/// Deterministic stack of CR 718 turn-control overrides (latest override wins; cleared at EOT).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnControlStack {
    overrides: Vec<TurnControlOverride>,
}

impl TurnControlStack {
    /// Creates an empty turn-control stack.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of active override entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.overrides.len()
    }

    /// Returns `true` when no turn-control overrides are active.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.overrides.is_empty()
    }

    /// Pushes a CR 718 turn-control override for `target_player` controlled by `controller`.
    ///
    /// Returns `false` if the stack has reached `MAX_TURN_CONTROLLERS`.
    pub fn push_turn_controller(&mut self, target_player: PlayerId, controller: PlayerId) -> bool {
        if self.overrides.len() >= MAX_TURN_CONTROLLERS {
            return false;
        }
        self.overrides.push(TurnControlOverride {
            target_player,
            controller,
        });
        true
    }

    /// Returns the effective decision-maker for `target_player` (latest override wins).
    #[must_use]
    pub fn effective_controller(&self, target_player: PlayerId) -> PlayerId {
        self.overrides
            .iter()
            .rev()
            .find(|o| o.target_player == target_player)
            .map_or(target_player, |o| o.controller)
    }

    /// Cleans up all CR 718 overrides targeting `target_player` at end of turn.
    pub fn end_turn_cleanup(&mut self, target_player: PlayerId) {
        self.overrides.retain(|o| o.target_player != target_player);
    }

    /// Removes overrides involving an eliminated player (either as target or controller).
    pub fn remove_player(&mut self, player: PlayerId) {
        self.overrides
            .retain(|o| o.target_player != player && o.controller != player);
    }
}
