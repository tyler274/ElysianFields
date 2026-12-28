//! Authoritative server state enforcing seat authentication and fog-of-war redaction.

use std::collections::BTreeMap;

use bevy::prelude::*;
use ef_mtg_politics::redact_for_seat;
use ef_mtg_rules::{GameEngine, PlayerId, PlayerStatus};
use ef_roguelike_pvpve::{BetrayalLobbyRule, PvPvERaidState, redact_pvpve_for_seat};

use crate::protocol::{
    BetrayalModeFlag, CommanderNetCommand, NetCommandError, PublicTableState, SeatPrivateSnapshot,
};

/// Maximum number of accepted command entries retained in `command_log`.
pub const MAX_COMMAND_LOG_ENTRIES: usize = 4_096;

/// Maximum number of rejected diagnostic entries retained in `last_errors`.
pub const MAX_ERROR_LOG_ENTRIES: usize = 1_024;

fn push_bounded(log: &mut Vec<String>, entry: String, cap: usize) {
    if cap == 0 {
        log.clear();
        return;
    }
    if log.len() >= cap {
        let drop_count = (log.len() - cap).saturating_add(1).min(log.len());
        let _ = log.drain(..drop_count);
    }
    log.push(entry);
}

/// Server-owned authoritative state for a multiplayer Commander and optional PvPvE raid table.
#[derive(Resource, Debug, Clone)]
pub struct AuthoritativeServerState {
    /// Deterministic Commander/MTG rules engine.
    pub engine: GameEngine,
    /// Authenticated mapping from transport client IDs to authorized player seats.
    pub seat_assignments: BTreeMap<u64, PlayerId>,
    /// Optional PvPvE betrayal raid state layered onto the table.
    pub pvpve: Option<PvPvERaidState>,
    /// Recorded politics ballot choices keyed by player seat.
    pub politics_votes: BTreeMap<PlayerId, usize>,
    /// Ordered audit trail of accepted client commands.
    pub command_log: Vec<String>,
    /// Ordered record of rejected command diagnostics.
    pub last_errors: Vec<String>,
}

impl AuthoritativeServerState {
    /// Creates a new authoritative server state with an empty client-assignment table.
    #[must_use]
    pub fn new(engine: GameEngine, pvpve: Option<PvPvERaidState>) -> Self {
        Self {
            engine,
            seat_assignments: BTreeMap::new(),
            pvpve,
            politics_votes: BTreeMap::new(),
            command_log: Vec::new(),
            last_errors: Vec::new(),
        }
    }

    /// Binds a transport `client_id` to the authoritative `seat` it may command.
    pub fn register_client(&mut self, client_id: u64, seat: PlayerId) {
        let _ = self.seat_assignments.insert(client_id, seat);
    }

    /// Authenticates `client_id`, executes `cmd`, and returns a seat-redacted snapshot.
    pub fn execute_client_command(
        &mut self,
        client_id: u64,
        cmd: CommanderNetCommand,
    ) -> Result<SeatPrivateSnapshot, NetCommandError> {
        let claimed_seat = cmd.seat();
        let Some(&expected_seat) = self.seat_assignments.get(&client_id) else {
            let err = NetCommandError::UnknownSeat(claimed_seat);
            push_bounded(
                &mut self.last_errors,
                format!("client {client_id}: {err}"),
                MAX_ERROR_LOG_ENTRIES,
            );
            return Err(err);
        };

        if expected_seat != claimed_seat {
            let err = NetCommandError::UnauthorizedSeat {
                expected: expected_seat,
                got: claimed_seat,
            };
            push_bounded(
                &mut self.last_errors,
                format!("client {client_id}: {err}"),
                MAX_ERROR_LOG_ENTRIES,
            );
            return Err(err);
        }

        if !self.engine.state.game.players.contains_key(&expected_seat) {
            let err = NetCommandError::UnknownSeat(expected_seat);
            push_bounded(
                &mut self.last_errors,
                format!("client {client_id}: {err}"),
                MAX_ERROR_LOG_ENTRIES,
            );
            return Err(err);
        }

        let label = cmd.kind_label();
        match cmd {
            CommanderNetCommand::SubmitGameAction { seat, action } => {
                if let Err(reason) = self.engine.apply_action(seat, action) {
                    let err = NetCommandError::RulesRejected(reason.plain_language_hint());
                    push_bounded(
                        &mut self.last_errors,
                        format!("client {client_id}: {err}"),
                        MAX_ERROR_LOG_ENTRIES,
                    );
                    return Err(err);
                }
            }
            CommanderNetCommand::CastPoliticsVote { seat, option_index } => {
                let _ = self.politics_votes.insert(seat, option_index);
            }
            CommanderNetCommand::SubmitPvPvEAction { seat, action } => {
                let Some(raid) = self.pvpve.as_mut() else {
                    let err = NetCommandError::PvPvENotActive;
                    push_bounded(
                        &mut self.last_errors,
                        format!("client {client_id}: {err}"),
                        MAX_ERROR_LOG_ENTRIES,
                    );
                    return Err(err);
                };
                if let Err(pvpve_err) = raid.apply_action(seat, action) {
                    let err = NetCommandError::PvPvERejected(pvpve_err.to_string());
                    push_bounded(
                        &mut self.last_errors,
                        format!("client {client_id}: {err}"),
                        MAX_ERROR_LOG_ENTRIES,
                    );
                    return Err(err);
                }
            }
            CommanderNetCommand::RequestRedactedSync { seat: _ } => {}
        }

        push_bounded(
            &mut self.command_log,
            format!("client {client_id} ({expected_seat}): {label}"),
            MAX_COMMAND_LOG_ENTRIES,
        );

        Ok(self.build_seat_snapshot(expected_seat))
    }

    /// Projects the non-secret public table summary suitable for broadcast replication.
    #[must_use]
    pub fn build_public_table_state(&self) -> PublicTableState {
        let game = &self.engine.state.game;
        let active_player = game.turn_order.active_player();
        let priority_player = game.priority.holder().unwrap_or(active_player);
        let active_player_count = game
            .players
            .values()
            .filter(|player| player.status == PlayerStatus::Active)
            .count();
        let betrayal_enabled = match self.pvpve.as_ref().map(|raid| raid.lobby_rule) {
            Some(BetrayalLobbyRule::PvPvEBetrayalEnabled { .. }) => BetrayalModeFlag::PvPvEEnabled,
            Some(BetrayalLobbyRule::PureCoOpOnly) | None => BetrayalModeFlag::PureCoOp,
        };

        PublicTableState {
            active_player,
            priority_player,
            turn_number: game.turn_order.turn_number(),
            step_or_phase: game.phase,
            stack_len: game.stack.len(),
            active_player_count,
            betrayal_enabled,
        }
    }

    /// Builds a fog-of-war snapshot strictly redacted for `viewer`.
    #[must_use]
    pub fn build_seat_snapshot(&self, viewer: PlayerId) -> SeatPrivateSnapshot {
        let mtg_view = redact_for_seat(&self.engine.state.game, viewer);
        let pvpve_view = self
            .pvpve
            .as_ref()
            .map(|raid| redact_pvpve_for_seat(raid, viewer));

        SeatPrivateSnapshot {
            viewer,
            mtg_view,
            pvpve_view,
        }
    }
}
