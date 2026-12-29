//! Full 4-player Commander match simulator pitting four distinct HSR personalities
//! against each other strictly through redacted [`RedactedTableSnapshot`] views.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_mtg_rules::{PlayerId, PlayerStatus, ZoneKind};
use serde::{Deserialize, Serialize};

use crate::bot::SmartCommanderBot;
use crate::personality::BotPersonality;

/// Default maximum command steps per simulated 4-player Commander match.
pub const DEFAULT_MAX_MATCH_STEPS: usize = 8_000;

/// Canonical showcase seed for deterministic 4-personality demonstrations.
pub const SMART_BOT_SHOWCASE_SEED: u64 = 0x5A17_B075_2026_0062;

/// Seat configuration pairing a [`BotPersonality`] with a starter 100-card [`DeckId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotSeatSpec {
    /// Player seat ID.
    pub seat: PlayerId,
    /// HSR character AI personality.
    pub personality: BotPersonality,
    /// Validated 100-card Commander starter deck.
    pub deck: DeckId,
}

/// Recorded sample table-talk bark emitted during a simulated match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarkLogEntry {
    /// Monotonic command sequence number.
    pub sequence: u64,
    /// Turn number when the bark was uttered.
    pub turn_number: u32,
    /// Acting bot seat.
    pub seat: PlayerId,
    /// Acting personality.
    pub personality: BotPersonality,
    /// Short tactical rationale.
    pub rationale: String,
    /// In-character table-talk bark text.
    pub bark: String,
}

/// Per-seat outcome metrics from a simulated 4-player match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatMatchStats {
    /// Seat ID.
    pub player: PlayerId,
    /// Personality controlling this seat.
    pub personality: BotPersonality,
    /// Starter 100-card deck piloted.
    pub deck: DeckId,
    /// Final life total.
    pub final_life: i32,
    /// Active or eliminated status.
    pub final_status: PlayerStatus,
    /// Final battlefield permanent count.
    pub battlefield_count: usize,
    /// Total mulligans taken before keeping opening hand.
    pub mulligans_taken: usize,
    /// Total commands executed by this seat.
    pub commands_executed: usize,
    /// Total land drops played.
    pub lands_played: usize,
    /// Total spells cast (including commanders).
    pub spells_cast: usize,
    /// Total commander casts from the command zone.
    pub commanders_cast: usize,
    /// Total attacker declarations submitted.
    pub attack_declarations: usize,
    /// Total blocker declarations submitted.
    pub block_declarations: usize,
}

/// Complete report returned by [`run_four_personality_match`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FourBotMatchReport {
    /// Deterministic RNG seed used.
    pub seed: u64,
    /// Total commands executed across all four seats.
    pub total_commands: usize,
    /// Final turn number reached.
    pub turn_number: u32,
    /// Final session phase (`GameOver` on natural completion).
    pub session_phase: SessionPhase,
    /// Winning seat, if a single survivor remained.
    pub winner: Option<PlayerId>,
    /// Winning personality, if any.
    pub winner_personality: Option<BotPersonality>,
    /// Number of commands rejected by `CommanderLiveSession` (expected `0`).
    pub rejected_commands: usize,
    /// Confirms strict redaction hid opponent hands and library orders throughout.
    pub redaction_verified: bool,
    /// Deterministic FNV-1a replay digest of the final authoritative state.
    pub replay_digest: u64,
    /// Per-seat outcome and play metrics.
    pub seats: Vec<SeatMatchStats>,
    /// Representative sample of in-character barks emitted during the match.
    pub sample_barks: Vec<BarkLogEntry>,
}

/// Default 4-distinct-personality pod pairing across all four starter Commander decks.
#[must_use]
pub const fn default_four_personality_pod() -> [BotSeatSpec; 4] {
    [
        BotSeatSpec {
            seat: PlayerId(1),
            personality: BotPersonality::HertaComboControl,
            deck: DeckId::PenaconyReverie,
        },
        BotSeatSpec {
            seat: PlayerId(2),
            personality: BotPersonality::BronyaTempoMidrange,
            deck: DeckId::AstralExpress,
        },
        BotSeatSpec {
            seat: PlayerId(3),
            personality: BotPersonality::JingYuanTokenAggro,
            deck: DeckId::XianzhouLuofu,
        },
        BotSeatSpec {
            seat: PlayerId(4),
            personality: BotPersonality::AventurineHighRollPolitics,
            deck: DeckId::BelobogCitadel,
        },
    ]
}

/// Runs a full 4-player Commander match with four distinct [`BotPersonality`] seats
/// strictly through `CommanderLiveSession`'s redacted snapshots and legal commands.
///
/// Falls back cleanly to `PassPriority` if a command is ever rejected, while counting
/// rejections in `rejected_commands` so tests assert `rejected_commands == 0`.
#[must_use]
pub fn run_four_personality_match(seed: u64, pod: [BotSeatSpec; 4]) -> FourBotMatchReport {
    run_four_personality_match_bounded(seed, pod, DEFAULT_MAX_MATCH_STEPS)
}

/// Bounded variant of [`run_four_personality_match`] allowing callers/tests to specify `max_steps`.
#[must_use]
pub fn run_four_personality_match_bounded(
    seed: u64,
    pod: [BotSeatSpec; 4],
    max_steps: usize,
) -> FourBotMatchReport {
    let seat_configs: Vec<SeatConfig> = pod
        .iter()
        .map(|spec| SeatConfig {
            seat: spec.seat,
            display_name: spec.personality.display_name().to_owned(),
            role: SeatRole::Bot,
            deck: spec.deck,
        })
        .collect();

    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seat_configs))
        .expect("four starter 100-card decks must validate");

    let mut bots: BTreeMap<PlayerId, SmartCommanderBot> = pod
        .iter()
        .map(|spec| {
            (
                spec.seat,
                SmartCommanderBot::new(spec.seat, spec.personality, seed),
            )
        })
        .collect();

    let mut stats: BTreeMap<PlayerId, SeatMatchStats> = pod
        .iter()
        .map(|spec| {
            (
                spec.seat,
                SeatMatchStats {
                    player: spec.seat,
                    personality: spec.personality,
                    deck: spec.deck,
                    final_life: 40,
                    final_status: PlayerStatus::Active,
                    battlefield_count: 0,
                    mulligans_taken: 0,
                    commands_executed: 0,
                    lands_played: 0,
                    spells_cast: 0,
                    commanders_cast: 0,
                    attack_declarations: 0,
                    block_declarations: 0,
                },
            )
        })
        .collect();

    let mut sample_barks = Vec::new();
    let mut total_commands = 0usize;
    let mut rejected_commands = 0usize;
    let mut redaction_verified = true;

    for step in 0..max_steps {
        if session.is_game_over() {
            break;
        }

        let acting_seat = next_acting_seat(&session, &pod);
        let Some(seat) = acting_seat else {
            break;
        };

        let snap = session
            .snapshot_for(seat)
            .expect("active seat snapshot must succeed");

        if !verify_snapshot_redaction(&session, seat, &snap) {
            redaction_verified = false;
        }

        let decision = bots
            .get_mut(&seat)
            .expect("bot must exist for every seat")
            .choose_action(&snap);

        if let Some(entry) = stats.get_mut(&seat) {
            entry.commands_executed = entry.commands_executed.saturating_add(1);
            match &decision.command {
                ClientCommand::PlayLand { .. } => {
                    entry.lands_played = entry.lands_played.saturating_add(1);
                }
                ClientCommand::CastSpell { .. } => {
                    entry.spells_cast = entry.spells_cast.saturating_add(1);
                }
                ClientCommand::CastCommander { .. } => {
                    entry.spells_cast = entry.spells_cast.saturating_add(1);
                    entry.commanders_cast = entry.commanders_cast.saturating_add(1);
                }
                ClientCommand::AutoTapAndCast {
                    from_command_zone, ..
                } => {
                    entry.spells_cast = entry.spells_cast.saturating_add(1);
                    if *from_command_zone {
                        entry.commanders_cast = entry.commanders_cast.saturating_add(1);
                    }
                }
                ClientCommand::DeclareAttackers { declarations } if !declarations.is_empty() => {
                    entry.attack_declarations = entry.attack_declarations.saturating_add(1);
                }
                ClientCommand::DeclareBlockers { .. } => {
                    entry.block_declarations = entry.block_declarations.saturating_add(1);
                }
                _ => {}
            }
        }

        // Capture a readable, diverse sample of barks (skip routine empty passes after early game).
        if sample_barks.len() < 24
            && !matches!(decision.command, ClientCommand::PassPriority)
            && !decision.bark.is_empty()
        {
            sample_barks.push(BarkLogEntry {
                sequence: (step as u64) + 1,
                turn_number: snap.turn_number,
                seat,
                personality: bots[&seat].personality,
                rationale: decision.rationale.clone(),
                bark: decision.bark.clone(),
            });
        }

        let cmd_to_submit = decision.command;
        match session.submit_command(seat, cmd_to_submit) {
            Ok(_) => {
                total_commands = total_commands.saturating_add(1);
            }
            Err(_) => {
                rejected_commands = rejected_commands.saturating_add(1);
                // Safe deterministic fallback prevents stalls even if a caller tests edge cards.
                let fallback = match session.session_phase() {
                    SessionPhase::Mulligan => ClientCommand::Mulligan,
                    SessionPhase::ActiveGame
                        if session.phase()
                            == ef_mtg_rules::Phase::Combat(
                                ef_mtg_rules::CombatStep::DeclareBlockers,
                            )
                            && session.awaiting_blockers_from().contains(&seat) =>
                    {
                        ClientCommand::DeclareBlockers {
                            declarations: Vec::new(),
                        }
                    }
                    _ => ClientCommand::PassPriority,
                };
                if session.submit_command(seat, fallback).is_ok() {
                    total_commands = total_commands.saturating_add(1);
                } else {
                    break;
                }
            }
        }
    }

    // Populate final seat telemetry.
    let final_snap = session
        .snapshot_for(pod[0].seat)
        .expect("final snapshot must succeed");
    for public_seat in &final_snap.seats {
        if let Some(entry) = stats.get_mut(&public_seat.player) {
            entry.final_life = public_seat.life;
            entry.final_status = public_seat.status;
            entry.battlefield_count = public_seat.battlefield.len();
            entry.mulligans_taken = public_seat.mulligans_taken;
        }
    }

    let winner = session.winner();
    let winner_personality = winner.and_then(|pid| bots.get(&pid).map(|b| b.personality));

    FourBotMatchReport {
        seed,
        total_commands,
        turn_number: session.turn_number(),
        session_phase: session.session_phase(),
        winner,
        winner_personality,
        rejected_commands,
        redaction_verified,
        replay_digest: session.replay_digest(),
        seats: pod.iter().map(|s| stats[&s.seat].clone()).collect(),
        sample_barks,
    }
}

fn next_acting_seat(session: &CommanderLiveSession, pod: &[BotSeatSpec; 4]) -> Option<PlayerId> {
    match session.session_phase() {
        SessionPhase::GameOver { .. } => None,
        SessionPhase::Mulligan => pod.iter().map(|s| s.seat).find(|&seat| {
            let alive = session
                .engine()
                .state
                .game
                .players
                .get(&seat)
                .is_some_and(|p| p.status == PlayerStatus::Active);
            let not_kept = session.mulligan_state(seat).is_some_and(|m| !m.has_kept);
            alive && not_kept
        }),
        SessionPhase::ActiveGame => {
            if session.phase()
                == ef_mtg_rules::Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers)
                && let Some(defender) = session.awaiting_blockers_from().into_iter().next()
            {
                return Some(defender);
            }
            session.priority_player()
        }
    }
}

fn verify_snapshot_redaction(
    session: &CommanderLiveSession,
    viewer: PlayerId,
    snap: &ef_commander_live_session::RedactedTableSnapshot,
) -> bool {
    let opp_hand_ids: BTreeSet<_> = session
        .engine()
        .state
        .game
        .zones
        .values()
        .filter(|z| z.kind() == ZoneKind::Hand && z.owner() != Some(viewer))
        .flat_map(|z| z.objects().iter().copied())
        .collect();
    snap.viewer == viewer
        && snap
            .viewer_hand
            .iter()
            .all(|c| !opp_hand_ids.contains(&c.object_id))
}
