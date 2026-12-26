//! Phase stops bar (per own vs. opponent turn across all 9 MTG Arena steps) and the
//! CR 903.9a Command-Zone replacement choice modal (`Return to Command Zone` vs
//! `Leave in Graveyard/Exile`).

use std::collections::BTreeSet;

use ef_arena_gui_state::PhaseStop;
use serde::{Deserialize, Serialize};

/// Distinguishes phase-stop preferences between the local player's turn and opponents' turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TurnOwnership {
    /// Local player's own turn.
    #[default]
    OwnTurn,
    /// Any opponent's turn.
    OpponentTurn,
}

/// Renderable state for one phase-stop pill along the horizontal bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseStopPillView {
    /// Step identifier from `ef-arena-gui-state`.
    pub stop: PhaseStop,
    /// Compact abbreviation (`UPK`, `DRW`, `M1`, ...).
    pub short_label: String,
    /// Full readable phase name.
    pub display_name: String,
    /// Which turn track this pill controls.
    pub owner: TurnOwnership,
    /// True when the stop pip is enabled.
    pub enabled: bool,
    /// True when this step is currently active on the matching turn track.
    pub is_current: bool,
}

/// Dual-track Phase Stops Bar supporting independent stop sets for own vs. opponent turns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseStopsBar {
    /// Enabled stops during the local player's own turn.
    pub own_turn_stops: BTreeSet<PhaseStop>,
    /// Enabled stops during opponents' turns.
    pub opponent_turn_stops: BTreeSet<PhaseStop>,
    /// Currently active step on the tabletop.
    pub current_step: PhaseStop,
    /// Whether the active turn belongs to the local player or an opponent.
    pub current_turn_owner: TurnOwnership,
}

impl Default for PhaseStopsBar {
    fn default() -> Self {
        Self::new()
    }
}

impl PhaseStopsBar {
    /// Builds a phase-stop bar with sensible default Arena Commander stops.
    #[must_use]
    pub fn new() -> Self {
        let mut own = BTreeSet::new();
        for stop in [
            PhaseStop::Main1,
            PhaseStop::Attackers,
            PhaseStop::Blockers,
            PhaseStop::Main2,
            PhaseStop::End,
        ] {
            own.insert(stop);
        }
        let mut opp = BTreeSet::new();
        for stop in [PhaseStop::Blockers, PhaseStop::End] {
            opp.insert(stop);
        }
        Self {
            own_turn_stops: own,
            opponent_turn_stops: opp,
            current_step: PhaseStop::Main1,
            current_turn_owner: TurnOwnership::OwnTurn,
        }
    }

    /// Toggles a stop on either the own-turn or opponent-turn track.
    ///
    /// Returns `true` if the stop is now enabled.
    pub fn toggle(&mut self, owner: TurnOwnership, stop: PhaseStop) -> bool {
        let set = match owner {
            TurnOwnership::OwnTurn => &mut self.own_turn_stops,
            TurnOwnership::OpponentTurn => &mut self.opponent_turn_stops,
        };
        if set.remove(&stop) {
            false
        } else {
            set.insert(stop);
            true
        }
    }

    /// Explicitly sets a stop enabled/disabled on the selected turn track.
    pub fn set_stop(&mut self, owner: TurnOwnership, stop: PhaseStop, enabled: bool) {
        let set = match owner {
            TurnOwnership::OwnTurn => &mut self.own_turn_stops,
            TurnOwnership::OpponentTurn => &mut self.opponent_turn_stops,
        };
        if enabled {
            set.insert(stop);
        } else {
            set.remove(&stop);
        }
    }

    /// Returns true if `stop` is enabled on `owner`.
    #[must_use]
    pub fn is_enabled(&self, owner: TurnOwnership, stop: PhaseStop) -> bool {
        match owner {
            TurnOwnership::OwnTurn => self.own_turn_stops.contains(&stop),
            TurnOwnership::OpponentTurn => self.opponent_turn_stops.contains(&stop),
        }
    }

    /// Returns true if the engine should pause priority at the currently active step and turn.
    #[must_use]
    pub fn should_stop_now(&self) -> bool {
        self.is_enabled(self.current_turn_owner, self.current_step)
    }

    /// Updates the highlighted current step and turn ownership from the latest table snapshot.
    pub fn sync_current_step(&mut self, step: PhaseStop, is_own_turn: bool) {
        self.current_step = step;
        self.current_turn_owner = if is_own_turn {
            TurnOwnership::OwnTurn
        } else {
            TurnOwnership::OpponentTurn
        };
    }

    /// Clears every stop on `owner`.
    pub fn clear_track(&mut self, owner: TurnOwnership) {
        match owner {
            TurnOwnership::OwnTurn => self.own_turn_stops.clear(),
            TurnOwnership::OpponentTurn => self.opponent_turn_stops.clear(),
        }
    }

    /// Enables all 9 phase stops on `owner`.
    pub fn enable_all_track(&mut self, owner: TurnOwnership) {
        let set = match owner {
            TurnOwnership::OwnTurn => &mut self.own_turn_stops,
            TurnOwnership::OpponentTurn => &mut self.opponent_turn_stops,
        };
        for stop in PhaseStop::ALL {
            set.insert(stop);
        }
    }

    /// Produces ordered pill views for all 9 steps on `owner`.
    #[must_use]
    pub fn pills(&self, owner: TurnOwnership) -> Vec<PhaseStopPillView> {
        PhaseStop::ALL
            .into_iter()
            .map(|stop| PhaseStopPillView {
                stop,
                short_label: stop.short_label().to_string(),
                display_name: stop.display_name().to_string(),
                owner,
                enabled: self.is_enabled(owner, stop),
                is_current: self.current_turn_owner == owner && self.current_step == stop,
            })
            .collect()
    }
}

/// Destination zone triggering a CR 903.9a command-zone replacement decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandZoneDestination {
    /// Commander moved to its owner's graveyard.
    Graveyard,
    /// Commander moved to exile.
    Exile,
    /// Commander would be put into its owner's library (replacement effect).
    Library,
    /// Commander would be put into its owner's hand (replacement effect).
    Hand,
}

impl CommandZoneDestination {
    /// Human-readable destination label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Graveyard => "Graveyard",
            Self::Exile => "Exile",
            Self::Library => "Library",
            Self::Hand => "Hand",
        }
    }
}

/// Player choice in response to a CR 903.9a command-zone replacement prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandZoneDecision {
    /// Return the commander to the Command Zone (next cast adds `+2` commander tax).
    ReturnToCommandZone,
    /// Leave the commander in its destination zone (e.g. for graveyard recursion).
    LeaveInDestination,
}

/// Queued CR 903.9a modal prompt for one commander.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingCommandZonePrompt {
    /// Server-assigned prompt ID.
    pub prompt_id: u64,
    /// Commander card object ID.
    pub commander_id: u64,
    /// Commander display name.
    pub commander_name: String,
    /// Owner seat index.
    pub owner_seat: u8,
    /// Destination zone the commander entered (or would enter).
    pub destination: CommandZoneDestination,
    /// Current commander tax surcharge.
    pub current_commander_tax: u32,
    /// Next commander tax if returned to the Command Zone (`+2`).
    pub next_commander_tax: u32,
    /// Short strategic hint (e.g. noting dies/ETB triggers still fired for graveyard/exile).
    pub hint_text: String,
}

impl PendingCommandZonePrompt {
    /// Primary button label for returning the commander to the Command Zone.
    #[must_use]
    pub fn return_button_label(&self) -> String {
        format!("Return to Command Zone (+{} Tax)", self.next_commander_tax)
    }

    /// Secondary button label for leaving the commander in its destination zone.
    #[must_use]
    pub fn leave_button_label(&self) -> String {
        format!("Leave in {}", self.destination.display_name())
    }
}

/// Modal queue handling single or simultaneous (partner) CR 903.9a commander decisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CommandZonePromptModal {
    /// FIFO queue of pending commander decisions.
    pub queue: Vec<PendingCommandZonePrompt>,
}

impl CommandZonePromptModal {
    /// Creates an empty command-zone modal queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns true when at least one commander choice requires player input.
    #[must_use]
    pub fn is_open(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Returns the front prompt currently displayed in the modal.
    #[must_use]
    pub fn active_prompt(&self) -> Option<&PendingCommandZonePrompt> {
        self.queue.first()
    }

    /// Queues a new CR 903.9a prompt unless the same `prompt_id` is already waiting.
    pub fn enqueue(&mut self, prompt: PendingCommandZonePrompt) {
        if !self.queue.iter().any(|p| p.prompt_id == prompt.prompt_id) {
            self.queue.push(prompt);
        }
    }

    /// Resolves the active front prompt and returns the decided prompt and choice.
    pub fn resolve_active(
        &mut self,
        decision: CommandZoneDecision,
    ) -> Option<(PendingCommandZonePrompt, CommandZoneDecision)> {
        if self.queue.is_empty() {
            return None;
        }
        let prompt = self.queue.remove(0);
        Some((prompt, decision))
    }

    /// Clears all pending prompts (e.g. on match exit or disconnect reset).
    pub fn clear(&mut self) {
        self.queue.clear();
    }
}
