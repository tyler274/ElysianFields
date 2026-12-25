//! Wire protocol types, replicated public table state, redacted seat snapshots, and errors.

use bevy::prelude::*;
use ef_mtg_politics::RedactedGameView;
use ef_mtg_rules::{GameAction, PlayerId, StepOrPhase};
use ef_roguelike_pvpve::{RaccoonAction, RedactedPvPvEView};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Indicates whether the table allows experimental PvPvE betrayal mechanics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetrayalModeFlag {
    /// Strict cooperative mode; no betrayal actions are accepted.
    #[default]
    PureCoOp,
    /// Experimental PvPvE betrayal rules are enabled for this lobby.
    PvPvEEnabled,
}

/// Client-to-server network command targeting an authoritative seated player.
#[derive(Debug, Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderNetCommand {
    /// Submits a rules-validated Magic/Commander action for `seat`.
    SubmitGameAction {
        /// Claimed seat identifier (must match the authenticated transport client).
        seat: PlayerId,
        /// Typed game action to execute.
        action: GameAction,
    },
    /// Records a politics vote choice for `seat`.
    CastPoliticsVote {
        /// Claimed seat identifier (must match the authenticated transport client).
        seat: PlayerId,
        /// Chosen ballot option index.
        option_index: usize,
    },
    /// Submits an experimental PvPvE betrayal action for `seat`.
    SubmitPvPvEAction {
        /// Claimed seat identifier (must match the authenticated transport client).
        seat: PlayerId,
        /// Typed Trashy Raccoon action to execute.
        action: RaccoonAction,
    },
    /// Requests a fresh seat-redacted snapshot without mutating match state.
    RequestRedactedSync {
        /// Claimed seat identifier (must match the authenticated transport client).
        seat: PlayerId,
    },
}

impl CommanderNetCommand {
    /// Returns the claimed seat targeted by this command.
    #[must_use]
    pub const fn seat(&self) -> PlayerId {
        match self {
            Self::SubmitGameAction { seat, .. }
            | Self::CastPoliticsVote { seat, .. }
            | Self::SubmitPvPvEAction { seat, .. }
            | Self::RequestRedactedSync { seat } => *seat,
        }
    }

    /// Returns a stable diagnostic label describing the command variant.
    #[must_use]
    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::SubmitGameAction { .. } => "submit_game_action",
            Self::CastPoliticsVote { .. } => "cast_politics_vote",
            Self::SubmitPvPvEAction { .. } => "submit_pvpve_action",
            Self::RequestRedactedSync { .. } => "request_redacted_sync",
        }
    }
}

/// Public table summary safe to replicate to every connected client.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicTableState {
    /// Player whose turn is currently active.
    pub active_player: PlayerId,
    /// Player currently holding priority (falls back to active player if unassigned).
    pub priority_player: PlayerId,
    /// Current 1-based turn counter.
    pub turn_number: u32,
    /// Current CR 500–514 step or phase.
    pub step_or_phase: StepOrPhase,
    /// Current number of spells and abilities on the LIFO stack.
    pub stack_len: usize,
    /// Count of non-eliminated players remaining in the match.
    pub active_player_count: usize,
    /// Whether experimental PvPvE betrayal rules are active for this table.
    pub betrayal_enabled: BetrayalModeFlag,
}

/// Fog-of-war snapshot safe to transmit solely to `viewer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatPrivateSnapshot {
    /// Seat receiving this redacted projection.
    pub viewer: PlayerId,
    /// Seat-redacted MTG/Commander state (hands and libraries properly hidden).
    pub mtg_view: RedactedGameView,
    /// Optional seat-redacted PvPvE betrayal state (covert allegiances hidden from opponents).
    pub pvpve_view: Option<RedactedPvPvEView>,
}

/// Typed rejection returned by the authoritative server when a command cannot execute.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NetCommandError {
    /// Client attempted to act for a seat it does not own.
    #[error("unauthorized seat: client owns {expected}, command claimed {got}")]
    UnauthorizedSeat {
        /// Seat assigned to the calling transport client.
        expected: PlayerId,
        /// Seat claimed inside the submitted command.
        got: PlayerId,
    },
    /// Rules engine rejected the submitted game action.
    #[error("rules rejected action: {0}")]
    RulesRejected(String),
    /// PvPvE raid state machine rejected the submitted betrayal action.
    #[error("pvpve rejected action: {0}")]
    PvPvERejected(String),
    /// Client submitted a PvPvE command on a table without an active PvPvE raid.
    #[error("pvpve mode is not active on this table")]
    PvPvENotActive,
    /// Referenced client or seat is not registered in the match.
    #[error("unknown seat: {0}")]
    UnknownSeat(PlayerId),
}
