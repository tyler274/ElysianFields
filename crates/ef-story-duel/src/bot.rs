//! Strictly deterministic bot AI for story sparring and multiplayer Commander pods.

use ef_mtg_rules::{GameState, Phase, PlayerId, PlayerStatus};
use serde::{Deserialize, Serialize};

/// High-level strategic personality driving deterministic bot choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotPersona {
    /// Prioritizes proactive tempo and attacking lines during main phases.
    Aggressive,
    /// Favors holding mana open to evaluate stack interactions.
    Control,
    /// Balances threat assessment and table politics in multiplayer pods.
    PoliticalCommander,
    /// Gentle, readable pacing tailored for guided tutorial encounters.
    TutorialSparringPartner,
}

/// Deterministic action chosen by a bot when queried on the current game state.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BotDecision {
    /// Pass priority to the next active player in APNAP order (CR 117.3d).
    PassPriority,
    /// Pause briefly before passing to signal an available response window.
    HoldForResponse {
        /// Plain-language rationale explaining why the bot paused.
        reason: String,
    },
    /// Advance past a step that does not grant normal priority (CR 502.4, CR 514.3).
    AdvanceStep,
    /// Concede the duel (CR 104.3a).
    Concede,
}

/// Chooses the next deterministic decision for `player` under `persona`.
///
/// Uses zero global state and zero randomness: identical inputs always produce
/// the exact same [`BotDecision`].
#[must_use]
pub fn choose_bot_decision(
    state: &GameState,
    player: PlayerId,
    persona: BotPersona,
) -> BotDecision {
    let Some(player_state) = state.players.get(&player) else {
        return BotDecision::PassPriority;
    };

    if player_state.status != PlayerStatus::Active {
        return BotDecision::PassPriority;
    }

    if !state.phase.grants_normal_priority() {
        return BotDecision::AdvanceStep;
    }

    if player_state.life <= 0 && persona != BotPersona::Aggressive {
        return BotDecision::Concede;
    }

    if let Some(top_item) = state.stack.peek() {
        let opponent_item = top_item.controller() != player;
        let has_open_mana = !player_state.mana_pool.is_empty();
        let first_pass_window = state.priority.consecutive_passes() == 0;

        if opponent_item && has_open_mana && first_pass_window {
            match persona {
                BotPersona::Control => {
                    return BotDecision::HoldForResponse {
                        reason: "evaluating stack interaction window".to_owned(),
                    };
                }
                BotPersona::PoliticalCommander => {
                    return BotDecision::HoldForResponse {
                        reason: "assessing table threat before stack resolution".to_owned(),
                    };
                }
                BotPersona::Aggressive | BotPersona::TutorialSparringPartner => {}
            }
        }
    }

    let is_main_phase = matches!(state.phase, Phase::PrecombatMain | Phase::PostcombatMain);
    let is_active_player = state.turn_order.active_player() == player;
    if persona == BotPersona::Aggressive
        && is_main_phase
        && is_active_player
        && state.stack.is_empty()
        && !player_state.mana_pool.is_empty()
        && state.priority.consecutive_passes() == 0
    {
        return BotDecision::HoldForResponse {
            reason: "main-phase deployment window with available mana".to_owned(),
        };
    }

    BotDecision::PassPriority
}
