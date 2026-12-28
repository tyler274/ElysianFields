//! Headless 4-player Commander pod and story encounter turn-loop orchestrator.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{GameState, ObjectId, PlayerId, PlayerStatus, PriorityOutcome, TurnOrderError};
use ef_stage3d_core::Stage3dValidationError;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::bot::{BotDecision, BotPersona, choose_bot_decision};
use crate::encounter::{EncounterMode, StoryBeatTrigger, StoryEncounterSpec};

/// Upper bound on turns allowed in a single headless pod simulation run.
pub const MAX_SIMULATION_TURNS: u32 = 10_000;

/// Deterministic scripted event injected into a pod rehearsal at the start of a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodScriptEvent {
    /// Sets a player's life total directly at the start of `turn`.
    SetPlayerLife {
        /// 1-based turn number at which to apply the event.
        turn: u32,
        /// Target seat.
        player: PlayerId,
        /// New life total.
        life: i32,
    },
    /// Records the first cast of a commander object at the start of `turn`.
    CommanderFirstCast {
        /// 1-based turn number at which to apply the event.
        turn: u32,
        /// Commander object identifier.
        commander: ObjectId,
    },
    /// Advances the encounter boss phase marker at the start of `turn`.
    BossPhaseShift {
        /// 1-based turn number at which to apply the event.
        turn: u32,
        /// New 1-based boss phase.
        phase: u8,
    },
}

/// Summary report emitted after simulating an encounter or Commander pod turn loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodSimulationReport {
    /// Total number of turns started/executed before exit.
    pub total_turns: u32,
    /// Total number of priority passes processed across all active seats.
    pub total_priority_passes: u32,
    /// Ordered list of cue hook `audio_cue_id` values fired during simulation.
    pub fired_cue_hooks: Vec<String>,
    /// Number of active players remaining when the loop terminated.
    pub final_active_players: usize,
    /// Whether execution stopped because `max_turns` was reached.
    pub reached_turn_limit: bool,
}

/// Typed errors returned when an encounter fails preflight validation or initialization.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum PodError {
    /// Encounter declares fewer than two seats.
    #[error("encounter requires at least 2 seats, got {count}")]
    TooFewSeats {
        /// Number of seats supplied.
        count: usize,
    },
    /// Multiplayer pod seat count does not match the declared `seat_count`.
    #[error("multiplayer pod expected {expected} seats, got {actual}")]
    SeatCountMismatch {
        /// Declared pod seat count.
        expected: u8,
        /// Actual number of seats in `spec.seats`.
        actual: usize,
    },
    /// `max_turns` must be strictly positive.
    #[error("max_turns must be at least 1")]
    ZeroMaxTurns,
    /// `max_turns` exceeds [`MAX_SIMULATION_TURNS`].
    #[error("max_turns {requested} exceeds cap {max_allowed}")]
    MaxTurnsExceeded {
        /// Requested turn limit.
        requested: u32,
        /// Hard maximum allowed per simulation run.
        max_allowed: u32,
    },
    /// Encounter declares two or more seats with the same [`PlayerId`].
    #[error("duplicate seat_id {seat_id:?} in encounter specification")]
    DuplicateSeatId {
        /// Duplicated seat identifier.
        seat_id: PlayerId,
    },
    /// Underlying rules engine rejected turn-order construction.
    #[error(transparent)]
    TurnOrder(#[from] TurnOrderError),
    /// Reader-facing encounter fields tripped the early-volume spoiler firewall.
    #[error("spoiler firewall violation(s) detected: {0:?}")]
    SpoilerFirewall(Vec<Stage3dValidationError>),
}

/// Runs a headless deterministic turn-loop simulation for `spec` up to `max_turns`.
///
/// Steps advance through CR 500-514 phases and rotate APNAP priority across all
/// active seats using [`choose_bot_decision`]. State-based actions are checked
/// and applied after every priority resolution and step transition.
///
/// For non-pod story encounters that declare `OnBossPhaseShift { phase }` hooks,
/// scripted boss phases advance deterministically at turn `phase * 2` when no
/// explicit [`PodScriptEvent`] has already shifted to that phase.
pub fn run_pod_turn_loop(
    spec: &StoryEncounterSpec,
    max_turns: u32,
) -> Result<PodSimulationReport, PodError> {
    run_pod_turn_loop_with_events(spec, max_turns, &[])
}

/// Runs [`run_pod_turn_loop`] with additional deterministic [`PodScriptEvent`] triggers.
pub fn run_pod_turn_loop_with_events(
    spec: &StoryEncounterSpec,
    max_turns: u32,
    events: &[PodScriptEvent],
) -> Result<PodSimulationReport, PodError> {
    validate_spec_preflight(spec, max_turns)?;

    let player_ids: Vec<PlayerId> = spec.seats.iter().map(|seat| seat.seat_id).collect();
    let personas: BTreeMap<PlayerId, BotPersona> = spec
        .seats
        .iter()
        .map(|seat| (seat.seat_id, effective_persona(seat.bot_persona, spec.mode)))
        .collect();
    let lead_seat = player_ids[0];

    let mut state = GameState::new_game(spec.format, player_ids)?;
    let mut fired_indices = BTreeSet::new();
    let mut fired_cue_hooks = Vec::new();
    let mut cast_commanders = BTreeSet::new();
    let mut current_boss_phase: u8 = 1;
    let mut total_priority_passes: u32 = 0;
    let mut completed_turns: u32 = 0;
    let mut reached_turn_limit = false;

    let mut ctx = TriggerContext {
        just_started: true,
        current_boss_phase,
        cast_commanders: &cast_commanders,
        lead_outcome: None,
    };
    evaluate_cue_hooks(spec, &state, &ctx, &mut fired_indices, &mut fired_cue_hooks);

    let has_explicit_phase_events = events
        .iter()
        .any(|event| matches!(event, PodScriptEvent::BossPhaseShift { .. }));

    loop {
        let turn = state.turn_order.turn_number();

        for event in events {
            match *event {
                PodScriptEvent::SetPlayerLife {
                    turn: ev_turn,
                    player,
                    life,
                } if ev_turn == turn => {
                    if let Some(player_state) = state.players.get_mut(&player) {
                        player_state.life = life;
                    }
                }
                PodScriptEvent::CommanderFirstCast {
                    turn: ev_turn,
                    commander,
                } if ev_turn == turn => {
                    let _ = cast_commanders.insert(commander);
                }
                PodScriptEvent::BossPhaseShift {
                    turn: ev_turn,
                    phase,
                } if ev_turn == turn && phase > current_boss_phase => {
                    current_boss_phase = phase;
                }
                _ => {}
            }
        }

        if !has_explicit_phase_events
            && !matches!(spec.mode, EncounterMode::MultiplayerCommanderPod { .. })
        {
            for hook in &spec.cue_hooks {
                if let StoryBeatTrigger::OnBossPhaseShift { phase } = hook.trigger {
                    let scripted_turn = u32::from(phase).saturating_mul(2);
                    if phase > current_boss_phase && turn >= scripted_turn {
                        current_boss_phase = phase;
                    }
                }
            }
        }

        apply_pending_sbas(&mut state);

        ctx = TriggerContext {
            just_started: false,
            current_boss_phase,
            cast_commanders: &cast_commanders,
            lead_outcome: None,
        };
        evaluate_cue_hooks(spec, &state, &ctx, &mut fired_indices, &mut fired_cue_hooks);

        let active_players = state.turn_order.apnap_order();
        if active_players.len() <= 1 {
            break;
        }

        if state.phase.grants_normal_priority() {
            let apnap = state.turn_order.apnap_order();
            let mut holds_remaining: usize = apnap.len();

            while let Some(holder) = state.priority.holder() {
                let persona = personas
                    .get(&holder)
                    .copied()
                    .unwrap_or(BotPersona::PoliticalCommander);

                let decision = choose_bot_decision(&state, holder, persona);
                match decision {
                    BotDecision::Concede => {
                        if let Some(player_state) = state.players.get_mut(&holder) {
                            player_state.life = 0;
                        }
                        apply_pending_sbas(&mut state);
                        break;
                    }
                    BotDecision::HoldForResponse { .. } if holds_remaining > 0 => {
                        holds_remaining = holds_remaining.saturating_sub(1);
                    }
                    BotDecision::PassPriority
                    | BotDecision::AdvanceStep
                    | BotDecision::HoldForResponse { .. } => {}
                }

                let outcome = state.priority.pass_priority(&apnap);
                total_priority_passes = total_priority_passes.saturating_add(1);
                if matches!(outcome, PriorityOutcome::ResolveTopOrAdvanceStep) {
                    break;
                }
            }

            if !state.stack.is_empty() {
                let _ = state.stack.pop();
            }
            apply_pending_sbas(&mut state);
        } else {
            let holder = state.turn_order.active_player();
            let persona = personas
                .get(&holder)
                .copied()
                .unwrap_or(BotPersona::PoliticalCommander);
            if matches!(
                choose_bot_decision(&state, holder, persona),
                BotDecision::Concede
            ) {
                if let Some(player_state) = state.players.get_mut(&holder) {
                    player_state.life = 0;
                }
                apply_pending_sbas(&mut state);
            }
        }

        if state.turn_order.apnap_order().len() <= 1 {
            break;
        }

        empty_all_mana_pools(&mut state);
        let (next_phase, is_new_turn) = state.phase.next_step();
        state.phase = next_phase;

        if is_new_turn {
            completed_turns = completed_turns.saturating_add(1);
            if completed_turns >= max_turns {
                reached_turn_limit = true;
                break;
            }
            let Some(next_active) = state.turn_order.advance_turn() else {
                break;
            };
            state.priority.grant_to_active(next_active);
        } else if next_phase.grants_normal_priority() {
            state
                .priority
                .grant_to_active(state.turn_order.active_player());
        }
    }

    let final_active_players = state.turn_order.apnap_order().len();
    let lead_outcome = if final_active_players <= 1 {
        let lead_alive = state
            .players
            .get(&lead_seat)
            .is_some_and(|p| p.status == PlayerStatus::Active);
        Some(if lead_alive {
            LeadOutcome::Victory
        } else {
            LeadOutcome::Defeat
        })
    } else {
        None
    };

    ctx = TriggerContext {
        just_started: false,
        current_boss_phase,
        cast_commanders: &cast_commanders,
        lead_outcome,
    };
    evaluate_cue_hooks(spec, &state, &ctx, &mut fired_indices, &mut fired_cue_hooks);

    let reported_turns = if reached_turn_limit {
        completed_turns
    } else {
        completed_turns.max(state.turn_order.turn_number())
    };

    Ok(PodSimulationReport {
        total_turns: reported_turns,
        total_priority_passes,
        fired_cue_hooks,
        final_active_players,
        reached_turn_limit,
    })
}

fn validate_spec_preflight(spec: &StoryEncounterSpec, max_turns: u32) -> Result<(), PodError> {
    if max_turns == 0 {
        return Err(PodError::ZeroMaxTurns);
    }
    if max_turns > MAX_SIMULATION_TURNS {
        return Err(PodError::MaxTurnsExceeded {
            requested: max_turns,
            max_allowed: MAX_SIMULATION_TURNS,
        });
    }
    if spec.seats.len() < 2 {
        return Err(PodError::TooFewSeats {
            count: spec.seats.len(),
        });
    }
    let mut seen_seats = BTreeSet::new();
    for seat in &spec.seats {
        if !seen_seats.insert(seat.seat_id) {
            return Err(PodError::DuplicateSeatId {
                seat_id: seat.seat_id,
            });
        }
    }
    if let EncounterMode::MultiplayerCommanderPod { seat_count } = spec.mode
        && usize::from(seat_count) != spec.seats.len()
    {
        return Err(PodError::SeatCountMismatch {
            expected: seat_count,
            actual: spec.seats.len(),
        });
    }
    spec.validate_spoiler_firewall()
        .map_err(PodError::SpoilerFirewall)?;
    Ok(())
}

fn effective_persona(configured: Option<BotPersona>, mode: EncounterMode) -> BotPersona {
    configured.unwrap_or(match mode {
        EncounterMode::GuidedTutorial => BotPersona::TutorialSparringPartner,
        EncounterMode::SinglePlayerStory => BotPersona::Aggressive,
        EncounterMode::MultiplayerCommanderPod { .. } => BotPersona::PoliticalCommander,
    })
}

fn apply_pending_sbas(state: &mut GameState) {
    let actions = state.check_state_based_actions();
    if !actions.is_empty() {
        state.apply_sba(&actions);
    }
}

fn empty_all_mana_pools(state: &mut GameState) {
    for player in state.players.values_mut() {
        player.mana_pool.empty_on_step_end();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LeadOutcome {
    Victory,
    Defeat,
}

struct TriggerContext<'a> {
    just_started: bool,
    current_boss_phase: u8,
    cast_commanders: &'a BTreeSet<ObjectId>,
    lead_outcome: Option<LeadOutcome>,
}

fn evaluate_cue_hooks(
    spec: &StoryEncounterSpec,
    state: &GameState,
    ctx: &TriggerContext<'_>,
    fired_indices: &mut BTreeSet<usize>,
    fired_cue_hooks: &mut Vec<String>,
) {
    for (idx, hook) in spec.cue_hooks.iter().enumerate() {
        if fired_indices.contains(&idx) {
            continue;
        }
        let matched = match hook.trigger {
            StoryBeatTrigger::OnDuelStart => ctx.just_started,
            StoryBeatTrigger::OnTurnNumber(target_turn) => {
                !ctx.just_started && state.turn_order.turn_number() == target_turn
            }
            StoryBeatTrigger::OnPlayerLifeAtOrBelow { player, life } => state
                .players
                .get(&player)
                .is_some_and(|player_state| player_state.life <= life),
            StoryBeatTrigger::OnCommanderFirstCast(commander_id) => {
                ctx.cast_commanders.contains(&commander_id)
            }
            StoryBeatTrigger::OnBossPhaseShift { phase } => ctx.current_boss_phase >= phase,
            StoryBeatTrigger::OnDuelVictory => ctx.lead_outcome == Some(LeadOutcome::Victory),
            StoryBeatTrigger::OnDuelDefeat => ctx.lead_outcome == Some(LeadOutcome::Defeat),
        };
        if matched {
            let _ = fired_indices.insert(idx);
            fired_cue_hooks.push(hook.audio_cue_id.clone());
        }
    }
}
