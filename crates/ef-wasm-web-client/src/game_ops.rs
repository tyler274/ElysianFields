//! Live 2-4 player Commander session orchestration and redacted tabletop view projection.

#![forbid(unsafe_code)]

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
    all_starter_decks,
};
use ef_mechanic_explainer::{ExplainDepth, MechanicExplainer};
use ef_mtg_rules::{CardKind, CombatStep, LossReason, ObjectId, Phase, PlayerId, PlayerStatus};

use crate::card_ui::build_tabletop_visuals;
use crate::protocol::{StarterDeckOption, TabletopView, WasmError, WasmGameAction};
use crate::ux_cinema::build_combat_preview;

const BOT_NAMES: [&str; 3] = ["Dan Heng (AI)", "March 7th (AI)", "Welt (AI)"];

/// Returns UI catalog descriptors for all built-in 100-card Commander starter decks.
#[must_use]
pub fn all_starter_deck_options() -> Vec<StarterDeckOption> {
    all_starter_decks()
        .into_iter()
        .map(|bp| StarterDeckOption {
            id: deck_id_slug(bp.id).to_owned(),
            name: bp.name,
            color_identity: bp.color_identity.to_string(),
            archetype: format!("{:?}", bp.archetype),
        })
        .collect()
}

/// Stable slug for a [`DeckId`].
#[must_use]
pub const fn deck_id_slug(id: DeckId) -> &'static str {
    match id {
        DeckId::AstralExpress => "astral_express",
        DeckId::BelobogCitadel => "belobog_citadel",
        DeckId::XianzhouLuofu => "xianzhou_luofu",
        DeckId::PenaconyReverie => "penacony_reverie",
    }
}

/// Parses a starter deck identifier (accepting snake_case or kebab-case).
#[must_use]
pub fn parse_deck_id(raw: &str) -> DeckId {
    match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "belobog_citadel" | "belobog_bastion" | "belobog" => DeckId::BelobogCitadel,
        "xianzhou_luofu" | "xianzhou_vanguard" | "xianzhou" => DeckId::XianzhouLuofu,
        "penacony_reverie" | "penacony_nocturne" | "penacony" => DeckId::PenaconyReverie,
        _ => DeckId::AstralExpress,
    }
}

/// Initializes a new authoritative 2-4 player Commander session with 1 human seat (`p0`)
/// and `1..=3` deterministic AI bot seats.
pub fn start_solo_session(
    player_name: &str,
    deck_id_raw: &str,
    bot_count: usize,
    seed: u64,
) -> Result<(CommanderLiveSession, String), WasmError> {
    let clamped_bots = bot_count.clamp(1, 3);
    let human_deck = parse_deck_id(deck_id_raw);
    let clean_name = if player_name.trim().is_empty() {
        "Trailblazer".to_owned()
    } else {
        player_name.trim().to_owned()
    };

    let mut seats = Vec::with_capacity(clamped_bots + 1);
    seats.push(SeatConfig {
        seat: PlayerId(0),
        display_name: clean_name,
        role: SeatRole::Human,
        deck: human_deck,
    });

    let all_decks = DeckId::ALL;
    let human_idx = all_decks.iter().position(|d| *d == human_deck).unwrap_or(0);

    for bot_idx in 0..clamped_bots {
        let deck = all_decks[(human_idx + bot_idx + 1) % all_decks.len()];
        seats.push(SeatConfig {
            seat: PlayerId((bot_idx + 1) as u32),
            display_name: BOT_NAMES[bot_idx % BOT_NAMES.len()].to_owned(),
            role: SeatRole::Bot,
            deck,
        });
    }

    let config = SessionConfig::new(seed, seats);
    let session = CommanderLiveSession::new(config)
        .map_err(|err| WasmError::Rejected(format!("failed to start session: {err}")))?;

    Ok((session, deck_id_slug(human_deck).to_owned()))
}

/// Executes a [`WasmGameAction`] for the human seat (`PlayerId(0)`) against `session`.
///
/// Returns `(summary_message, bot_steps_executed)`.
pub fn apply_game_action(
    session: &mut CommanderLiveSession,
    action: WasmGameAction,
) -> Result<(String, usize), WasmError> {
    let human = PlayerId(0);

    match action {
        WasmGameAction::AdvanceBotTurns { max_steps } => {
            let cap = max_steps.clamp(1, 500);
            let mut bot_steps = 0usize;
            let mut auto_passes = 0usize;

            match session.session_phase() {
                SessionPhase::GameOver { .. } => {}
                SessionPhase::Mulligan => {
                    bot_steps = session
                        .run_bots_until_human_or_end(cap)
                        .map_err(|err| WasmError::Rejected(err.message()))?;
                }
                SessionPhase::ActiveGame => {
                    if session.active_player() == human {
                        if session.phase() == Phase::Combat(CombatStep::DeclareBlockers)
                            && session.awaiting_blockers_from().contains(&human)
                        {
                            let _ = session
                                .submit_command(
                                    human,
                                    ClientCommand::DeclareBlockers {
                                        declarations: Vec::new(),
                                    },
                                )
                                .map_err(|err| WasmError::Rejected(err.message()))?;
                            auto_passes = auto_passes.saturating_add(1);
                        } else if session.priority_player() == Some(human) {
                            let _ = session
                                .submit_command(human, ClientCommand::PassPriority)
                                .map_err(|err| WasmError::Rejected(err.message()))?;
                            auto_passes = auto_passes.saturating_add(1);
                        }
                        let steps = session
                            .run_bots_until_human_or_end(cap)
                            .map_err(|err| WasmError::Rejected(err.message()))?;
                        bot_steps = bot_steps.saturating_add(steps);
                    } else {
                        while bot_steps.saturating_add(auto_passes) < cap
                            && session.session_phase() == SessionPhase::ActiveGame
                        {
                            let remaining =
                                cap.saturating_sub(bot_steps.saturating_add(auto_passes));
                            let steps = session
                                .run_bots_until_human_or_end(remaining)
                                .map_err(|err| WasmError::Rejected(err.message()))?;
                            bot_steps = bot_steps.saturating_add(steps);

                            if session.session_phase() != SessionPhase::ActiveGame {
                                break;
                            }

                            let on_human_turn = session.active_player() == human;
                            let stack_empty = session.engine().state.game.stack.is_empty();
                            let in_beginning = matches!(session.phase(), Phase::Beginning(_));
                            if on_human_turn && (!in_beginning || !stack_empty) {
                                break;
                            }

                            if session.phase() == Phase::Combat(CombatStep::DeclareBlockers)
                                && session.awaiting_blockers_from().contains(&human)
                            {
                                let _ = session
                                    .submit_command(
                                        human,
                                        ClientCommand::DeclareBlockers {
                                            declarations: Vec::new(),
                                        },
                                    )
                                    .map_err(|err| WasmError::Rejected(err.message()))?;
                                auto_passes = auto_passes.saturating_add(1);
                                continue;
                            }

                            if session.priority_player() == Some(human) {
                                let _ = session
                                    .submit_command(human, ClientCommand::PassPriority)
                                    .map_err(|err| WasmError::Rejected(err.message()))?;
                                auto_passes = auto_passes.saturating_add(1);
                                continue;
                            }

                            break;
                        }
                    }
                }
            }

            let summary = if auto_passes > 0 {
                format!(
                    "Advanced {bot_steps} AI bot action(s) (auto-passed Seat 0 {auto_passes} time(s))."
                )
            } else {
                format!("Advanced {bot_steps} AI bot action(s).")
            };
            Ok((summary, bot_steps))
        }
        WasmGameAction::KeepHand { bottom_card_ids } => {
            let chosen_bottom = if bottom_card_ids.is_empty() {
                let required = session.mulligan_state(human).map_or(
                    0,
                    ef_commander_live_session::MulliganState::awaiting_bottom_count,
                );
                if required > 0 {
                    let snap = session
                        .snapshot_for(human)
                        .map_err(|err| WasmError::Rejected(err.message()))?;
                    snap.viewer_hand
                        .iter()
                        .rev()
                        .take(required)
                        .map(|c| c.object_id)
                        .collect()
                } else {
                    Vec::new()
                }
            } else {
                bottom_card_ids
            };
            let outcome = session
                .submit_command(
                    human,
                    ClientCommand::KeepHand {
                        bottom_card_ids: chosen_bottom,
                    },
                )
                .map_err(|err| WasmError::Rejected(err.message()))?;
            let bot_steps = session
                .run_bots_until_human_or_end(60)
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, bot_steps))
        }
        WasmGameAction::Mulligan => {
            let outcome = session
                .submit_command(human, ClientCommand::Mulligan)
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::PlayLand { object_id } => {
            let outcome = session
                .submit_command(human, ClientCommand::PlayLand { object_id })
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::CastSpell {
            object_id,
            targets,
            auto_tap,
        } => {
            let is_land = session
                .engine()
                .state
                .objects
                .get(&object_id)
                .is_some_and(|meta| meta.kind == CardKind::Land);
            let cmd = if is_land {
                ClientCommand::PlayLand { object_id }
            } else if auto_tap {
                ClientCommand::AutoTapAndCast {
                    object_id,
                    targets,
                    from_command_zone: false,
                }
            } else {
                ClientCommand::CastSpell { object_id, targets }
            };
            let outcome = session
                .submit_command(human, cmd)
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::CastCommander {
            object_id,
            targets,
            auto_tap,
        } => {
            let cmd = if auto_tap {
                ClientCommand::AutoTapAndCast {
                    object_id,
                    targets,
                    from_command_zone: true,
                }
            } else {
                ClientCommand::CastCommander { object_id, targets }
            };
            let outcome = session
                .submit_command(human, cmd)
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::TapForMana { object_id, color } => {
            let outcome = session
                .submit_command(human, ClientCommand::TapForMana { object_id, color })
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::DeclareAttackers { declarations } => {
            let outcome = session
                .submit_command(human, ClientCommand::DeclareAttackers { declarations })
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::DeclareBlockers { declarations } => {
            let outcome = session
                .submit_command(human, ClientCommand::DeclareBlockers { declarations })
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::PassPriority => {
            let outcome = session
                .submit_command(human, ClientCommand::PassPriority)
                .map_err(|err| WasmError::Rejected(err.message()))?;
            let bot_steps = session
                .run_bots_until_human_or_end(60)
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, bot_steps))
        }
        WasmGameAction::Concede => {
            let outcome = session
                .submit_command(human, ClientCommand::Concede)
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
        WasmGameAction::ChatEmote { emote_id, message } => {
            let outcome = session
                .submit_command(human, ClientCommand::ChatEmote { emote_id, message })
                .map_err(|err| WasmError::Rejected(err.message()))?;
            Ok((outcome.summary, 0))
        }
    }
}

/// Formats a rule-backed [`LossReason`] into a concise pure-ASCII display label.
#[must_use]
pub const fn format_loss_reason(reason: LossReason) -> &'static str {
    match reason {
        LossReason::ZeroOrLessLife => "Life <= 0",
        LossReason::LethalCommanderDamage(_) => "Commander Damage",
        LossReason::LethalPoison => "Poison Counters",
        LossReason::EmptyLibraryDraw => "Library Empty",
        LossReason::Conceded => "Player Conceded",
    }
}

/// Projects the authoritative session into a redaction-safe [`TabletopView`] for seat `0`.
pub fn project_tabletop(
    session: &CommanderLiveSession,
    seed: u64,
    selected_deck_id: &str,
    last_bot_steps: usize,
    explainer: &MechanicExplainer,
    depth: ExplainDepth,
    hovered_card_id: Option<ObjectId>,
) -> Result<TabletopView, WasmError> {
    let human = PlayerId(0);
    let snapshot = session
        .snapshot_for(human)
        .map_err(|err| WasmError::Rejected(err.message()))?;
    let session_phase = snapshot.session_phase;
    let viewer_status = snapshot
        .seats
        .iter()
        .find(|s| s.player == human)
        .map(|s| s.status);
    let (viewer_eliminated, viewer_loss_reason) = match viewer_status {
        Some(PlayerStatus::Lost(reason)) => (true, Some(format_loss_reason(reason).to_owned())),
        _ => (false, None),
    };
    let awaiting_human = if viewer_eliminated {
        false
    } else {
        match session_phase {
            SessionPhase::GameOver { .. } => false,
            SessionPhase::Mulligan => session.mulligan_state(human).is_some_and(|m| !m.has_kept),
            SessionPhase::ActiveGame => {
                snapshot.priority_player == Some(human)
                    || snapshot.combat.awaiting_blockers_from.contains(&human)
            }
        }
    };
    let (hand_cards, commander_cards, battlefield_cards, hover_preview) =
        build_tabletop_visuals(&snapshot, explainer, depth, hovered_card_id);
    let combat_preview = Some(build_combat_preview(&snapshot, human));

    Ok(TabletopView {
        seed,
        selected_deck_id: selected_deck_id.to_owned(),
        human_seat: human.0,
        session_phase,
        last_bot_steps,
        awaiting_human,
        snapshot,
        hand_cards,
        commander_cards,
        battlefield_cards,
        hover_preview,
        combat_preview,
        viewer_eliminated,
        viewer_loss_reason,
    })
}
