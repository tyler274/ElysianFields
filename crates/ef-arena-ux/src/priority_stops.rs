//! Configurable priority stop rules and smart-pass evaluation.

use std::collections::BTreeSet;

use ef_mtg_rules::{GameState, PlayerId, StepOrPhase};
use serde::{Deserialize, Serialize};

/// Player preference for how aggressively the UI pauses at priority windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ControlMode {
    /// Auto-passes windows without configured stops or matching stack threats.
    #[default]
    SmartPass,
    /// Pauses at every priority window regardless of stops or stack contents.
    FullControl,
}

/// Policy controlling whether a non-empty stack forces a pause under [`ControlMode::SmartPass`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StackStopPolicy {
    /// Pause whenever any item is on the stack, even without legal responses.
    AlwaysPause,
    /// Pause on a non-empty stack only when the player has at least one legal response.
    #[default]
    PauseOnlyIfLegalResponse,
}

/// Per-player priority stop configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PriorityStopConfig {
    /// Overall pass mode (`SmartPass` or `FullControl`).
    pub control_mode: ControlMode,
    /// Explicit steps/phases to stop on during the player's own turn.
    pub own_turn_stops: BTreeSet<StepOrPhase>,
    /// Explicit steps/phases to stop on during an opponent's turn.
    pub opponent_turn_stops: BTreeSet<StepOrPhase>,
    /// How to handle a non-empty stack when using [`ControlMode::SmartPass`].
    pub stack_stop_policy: StackStopPolicy,
}

/// Decision returned by [`should_pause_for_player`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseDecision {
    /// Pause and hand priority control to the player with a human-readable explanation.
    Pause {
        /// Plain-language reason why priority paused here.
        reason: String,
    },
    /// Automatically pass priority without interrupting the player.
    AutoPass,
}

/// Evaluates whether the presentation shell should pause for `player` at the current window.
#[must_use]
pub fn should_pause_for_player(
    state: &GameState,
    player: PlayerId,
    legal_action_count: usize,
    stack_non_empty: bool,
    config: &PriorityStopConfig,
) -> PauseDecision {
    if config.control_mode == ControlMode::FullControl {
        return PauseDecision::Pause {
            reason: "Full control is active; pausing at every priority window.".to_owned(),
        };
    }

    if stack_non_empty {
        match config.stack_stop_policy {
            StackStopPolicy::AlwaysPause => {
                return PauseDecision::Pause {
                    reason: "Stack is non-empty and stack stop policy is set to always pause."
                        .to_owned(),
                };
            }
            StackStopPolicy::PauseOnlyIfLegalResponse if legal_action_count > 0 => {
                return PauseDecision::Pause {
                    reason: format!(
                        "Stack is non-empty with {legal_action_count} legal response(s) available."
                    ),
                };
            }
            StackStopPolicy::PauseOnlyIfLegalResponse => {}
        }
    }

    let is_own_turn = state.turn_order.active_player() == player;
    if is_own_turn && config.own_turn_stops.contains(&state.phase) {
        return PauseDecision::Pause {
            reason: format!("Configured stop reached on your turn at {:?}.", state.phase),
        };
    }
    if !is_own_turn && config.opponent_turn_stops.contains(&state.phase) {
        return PauseDecision::Pause {
            reason: format!(
                "Configured stop reached on opponent's turn at {:?}.",
                state.phase
            ),
        };
    }

    PauseDecision::AutoPass
}
