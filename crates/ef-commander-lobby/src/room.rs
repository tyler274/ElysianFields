//! 2-6 player Commander room lifecycle, host transfer, and Rule 0 negotiation.

use ef_match_controller::MatchPhase;
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::emotes::EmoteId;
use crate::timers::{DEFAULT_CHESS_CLOCK_SECS, TimerEvent};

/// Minimum number of seated players required to start a Commander room.
pub const MIN_COMMANDER_SEATS: usize = 2;

/// Maximum number of seated players allowed in a Commander room.
pub const MAX_COMMANDER_SEATS: usize = 6;

/// Default turn timer (seconds) proposed in fresh Rule 0 agreements.
pub const DEFAULT_RULE0_TURN_TIMER_SECS: u32 = 60;

/// Lifecycle phase of a multiplayer Commander room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomPhase {
    /// Players are joining and selecting decks.
    Open,
    /// Table is negotiating and voting on Rule 0 house-rule terms.
    Rule0Negotiation,
    /// Rule 0 consensus reached; waiting for every seated player to ready up.
    ReadyCheck,
    /// Match is actively running.
    InMatch,
    /// Match concluded; room may reopen for another game.
    PostGame,
}

/// Five-tier Commander power bracket for Rule 0 matchmaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerBracket {
    /// Bracket 1: thematic exhibition decks.
    Exhibition1,
    /// Bracket 2: core precon-equivalent decks.
    Core2,
    /// Bracket 3: upgraded casual decks.
    Upgraded3,
    /// Bracket 4: optimized high-power decks.
    Optimized4,
    /// Bracket 5: competitive Commander (cEDH).
    Competitive5,
}

/// Pre-game Rule 0 table agreement negotiated before ready check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0Agreement {
    /// Target power bracket agreed by the table.
    pub power_bracket: PowerBracket,
    /// Whether each player's first London Mulligan bottoms zero cards.
    pub free_first_mulligan: bool,
    /// Whether proxy cards are allowed for this room.
    pub allow_proxies: bool,
    /// Additional house-banned card names layered atop format defaults.
    pub banned_cards_override: Vec<String>,
    /// Per-priority turn timer in seconds.
    pub turn_timer_secs: u32,
    /// Per-seat chess clock budget in seconds.
    pub chess_clock_secs: u32,
}

impl Default for Rule0Agreement {
    fn default() -> Self {
        Self {
            power_bracket: PowerBracket::Upgraded3,
            free_first_mulligan: true,
            allow_proxies: false,
            banned_cards_override: Vec::new(),
            turn_timer_secs: DEFAULT_RULE0_TURN_TIMER_SECS,
            chess_clock_secs: DEFAULT_CHESS_CLOCK_SECS,
        }
    }
}

/// Seated participant state tracked inside [`CommanderRoom`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatMember {
    /// Stable seat identifier.
    pub player_id: PlayerId,
    /// Public display name shown in the lobby.
    pub display_name: String,
    /// Deck title presented during Rule 0 negotiation.
    pub deck_name: String,
    /// Whether the seat is ready to launch the match.
    pub ready: bool,
    /// Whether the seat currently has an active connection.
    pub connected: bool,
    /// Whether the seat has accepted the active [`Rule0Agreement`].
    pub rule0_vote_accepted: bool,
}

/// Serializable room event emitted into the monotonic catch-up log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomEvent {
    /// A player joined the lobby.
    PlayerJoined {
        /// Joined player seat.
        player_id: PlayerId,
        /// Display name.
        display_name: String,
        /// Selected deck name.
        deck_name: String,
    },
    /// A player left the lobby.
    PlayerLeft {
        /// Departed player seat.
        player_id: PlayerId,
        /// Updated host after departure, if any.
        new_host: Option<PlayerId>,
    },
    /// Host privileges moved from one seat to another.
    HostTransferred {
        /// Previous host seat.
        from: PlayerId,
        /// New host seat.
        to: PlayerId,
    },
    /// A new Rule 0 agreement was proposed.
    Rule0Proposed {
        /// Seat that submitted the proposal.
        proposer: PlayerId,
        /// Proposed terms.
        agreement: Rule0Agreement,
    },
    /// A seat voted on the active Rule 0 proposal.
    Rule0Voted {
        /// Voting seat.
        player_id: PlayerId,
        /// `true` for accept, `false` for veto/reject.
        accepted: bool,
    },
    /// A seat toggled its ready state.
    ReadyChanged {
        /// Seat whose ready flag changed.
        player_id: PlayerId,
        /// New ready flag value.
        ready: bool,
    },
    /// The room transitioned between lifecycle phases.
    PhaseChanged {
        /// Previous phase.
        from: RoomPhase,
        /// New phase.
        to: RoomPhase,
    },
    /// A seated player disconnected.
    PlayerDisconnected {
        /// Disconnected seat.
        player_id: PlayerId,
    },
    /// A previously disconnected player reconnected.
    PlayerReconnected {
        /// Reconnected seat.
        player_id: PlayerId,
    },
    /// The match launched under the agreed Rule 0 terms.
    MatchStarted {
        /// Total seated player count (`2..=6`).
        player_count: usize,
        /// Locked Rule 0 agreement.
        agreement: Rule0Agreement,
    },
    /// The match finished and moved to post-game.
    MatchFinished,
    /// A timer alert occurred during play.
    TimerAlert {
        /// Timer event emitted by the rope/chess clock state machine.
        event: TimerEvent,
    },
    /// An emote was accepted for broadcast.
    EmoteBroadcast {
        /// Sender seat.
        sender: PlayerId,
        /// Emote identifier.
        emote: EmoteId,
        /// Timestamp in milliseconds.
        timestamp_ms: u64,
    },
}

/// Event paired with its monotonic 1-based sequence number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedRoomEvent {
    /// Strictly increasing sequence number assigned when recorded.
    pub seq: u64,
    /// Recorded event payload.
    pub event: RoomEvent,
}

/// Typed validation and lifecycle errors emitted by [`CommanderRoom`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LobbyError {
    /// Room already holds the maximum of 6 players.
    #[error("commander room is full (max {max} players)")]
    RoomFull {
        /// Configured player cap.
        max: usize,
    },
    /// Attempted to seat a player ID already in the room.
    #[error("player {0} is already seated")]
    PlayerAlreadySeated(PlayerId),
    /// Referenced player ID is not seated in the room.
    #[error("player {0} is not seated in this room")]
    PlayerNotFound(PlayerId),
    /// Player count fell outside `2..=6`.
    #[error("invalid player count {count}: expected {min}..={max}")]
    InvalidPlayerCount {
        /// Observed player count.
        count: usize,
        /// Minimum allowed count.
        min: usize,
        /// Maximum allowed count.
        max: usize,
    },
    /// Action is not permitted during the current room phase.
    #[error("invalid room phase {actual:?}: expected {expected}")]
    InvalidPhase {
        /// Human-readable description of permitted phases.
        expected: &'static str,
        /// Observed phase.
        actual: RoomPhase,
    },
    /// Action requires unanimous Rule 0 acceptance without active veto.
    #[error("rule 0 consensus has not been reached by all seated players")]
    Rule0ConsensusRequired,
    /// One or more seats are not ready to launch the match.
    #[error("seats not ready: {0:?}")]
    SeatsNotReady(Vec<PlayerId>),
    /// One or more seats are disconnected.
    #[error("seats disconnected: {0:?}")]
    SeatsDisconnected(Vec<PlayerId>),
    /// Proposed Rule 0 terms failed sanity validation.
    #[error("invalid rule 0 proposal: {0}")]
    InvalidRule0Proposal(String),
}

/// Authoritative 2-6 player Commander room state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderRoom {
    /// Unique identifier for this room.
    pub room_id: String,
    /// Current host seat (transfers automatically on host departure).
    pub host: Option<PlayerId>,
    /// Current room lifecycle phase.
    pub phase: RoomPhase,
    /// Ordered list of seated participants.
    pub seats: Vec<SeatMember>,
    /// Currently active or proposed Rule 0 agreement.
    pub rule0: Rule0Agreement,
    /// Seat that authored the most recent Rule 0 proposal.
    pub rule0_proposer: Option<PlayerId>,
    /// Seat that most recently vetoed the active Rule 0 proposal, if any.
    pub rule0_vetoed_by: Option<PlayerId>,
    /// Monotonic event sequence counter (0 before any events are logged).
    next_seq: u64,
    /// Ordered log of room events for reconnect delta catch-up.
    event_log: Vec<LoggedRoomEvent>,
}

impl CommanderRoom {
    /// Creates an empty open Commander room.
    #[must_use]
    pub fn new_empty(room_id: impl Into<String>) -> Self {
        Self {
            room_id: room_id.into(),
            host: None,
            phase: RoomPhase::Open,
            seats: Vec::new(),
            rule0: Rule0Agreement::default(),
            rule0_proposer: None,
            rule0_vetoed_by: None,
            next_seq: 0,
            event_log: Vec::new(),
        }
    }

    /// Creates an open Commander room seeded with its initial host seat.
    #[must_use]
    pub fn new(
        room_id: impl Into<String>,
        host: PlayerId,
        display_name: impl Into<String>,
        deck_name: impl Into<String>,
    ) -> Self {
        let mut room = Self::new_empty(room_id);
        let name = display_name.into();
        let deck = deck_name.into();
        room.host = Some(host);
        room.seats.push(SeatMember {
            player_id: host,
            display_name: name.clone(),
            deck_name: deck.clone(),
            ready: false,
            connected: true,
            rule0_vote_accepted: false,
        });
        let _ = room.record_event(RoomEvent::PlayerJoined {
            player_id: host,
            display_name: name,
            deck_name: deck,
        });
        room
    }

    /// Maps the lobby phase onto the shared [`MatchPhase`] enum.
    #[must_use]
    pub const fn to_match_phase(&self) -> MatchPhase {
        match self.phase {
            RoomPhase::Open | RoomPhase::Rule0Negotiation | RoomPhase::ReadyCheck => {
                MatchPhase::Lobby
            }
            RoomPhase::InMatch => MatchPhase::ActiveGame,
            RoomPhase::PostGame => MatchPhase::MatchComplete,
        }
    }

    /// Returns the most recently assigned event sequence number (0 if empty).
    #[must_use]
    pub const fn current_seq(&self) -> u64 {
        self.next_seq
    }

    /// Returns all logged events with `seq > last_seen_seq` in ascending order.
    #[must_use]
    pub fn events_since(&self, last_seen_seq: u64) -> Vec<LoggedRoomEvent> {
        self.event_log
            .iter()
            .filter(|entry| entry.seq > last_seen_seq)
            .cloned()
            .collect()
    }

    /// Looks up a seated member by [`PlayerId`].
    #[must_use]
    pub fn seat(&self, player_id: PlayerId) -> Option<&SeatMember> {
        self.seats
            .iter()
            .find(|member| member.player_id == player_id)
    }

    /// Appends an event to the monotonic log and returns its assigned sequence number.
    pub fn record_event(&mut self, event: RoomEvent) -> u64 {
        self.next_seq = self.next_seq.saturating_add(1);
        let seq = self.next_seq;
        self.event_log.push(LoggedRoomEvent { seq, event });
        seq
    }

    /// Seats a new player in the room (enforcing the 6-player cap).
    pub fn join(
        &mut self,
        player_id: PlayerId,
        display_name: impl Into<String>,
        deck_name: impl Into<String>,
    ) -> Result<u64, LobbyError> {
        if !matches!(
            self.phase,
            RoomPhase::Open | RoomPhase::Rule0Negotiation | RoomPhase::ReadyCheck
        ) {
            return Err(LobbyError::InvalidPhase {
                expected: "open, rule0_negotiation, or ready_check",
                actual: self.phase,
            });
        }
        if self.seat(player_id).is_some() {
            return Err(LobbyError::PlayerAlreadySeated(player_id));
        }
        if self.seats.len() >= MAX_COMMANDER_SEATS {
            return Err(LobbyError::RoomFull {
                max: MAX_COMMANDER_SEATS,
            });
        }

        let name = display_name.into();
        let deck = deck_name.into();
        if self.host.is_none() {
            self.host = Some(player_id);
        }

        // Joining resets ready flags and drops ReadyCheck back to Rule0Negotiation so the
        // newcomer must vote on the table's Rule 0 terms.
        if self.phase == RoomPhase::ReadyCheck {
            self.clear_ready_flags();
            self.transition_phase(RoomPhase::Rule0Negotiation);
        }

        self.seats.push(SeatMember {
            player_id,
            display_name: name.clone(),
            deck_name: deck.clone(),
            ready: false,
            connected: true,
            rule0_vote_accepted: false,
        });

        Ok(self.record_event(RoomEvent::PlayerJoined {
            player_id,
            display_name: name,
            deck_name: deck,
        }))
    }

    /// Removes a player from the room and transfers host if the host left.
    ///
    /// Returns the new host seat (if the room still has at least one player).
    pub fn leave(&mut self, player_id: PlayerId) -> Result<Option<PlayerId>, LobbyError> {
        let Some(index) = self
            .seats
            .iter()
            .position(|member| member.player_id == player_id)
        else {
            return Err(LobbyError::PlayerNotFound(player_id));
        };
        let _ = self.seats.remove(index);

        let previous_host = self.host;
        let mut transferred_to = None;
        if previous_host == Some(player_id) {
            self.host = self.seats.first().map(|member| member.player_id);
            transferred_to = self.host;
        }

        let _ = self.record_event(RoomEvent::PlayerLeft {
            player_id,
            new_host: self.host,
        });
        if let Some(new_host) = transferred_to {
            let _ = self.record_event(RoomEvent::HostTransferred {
                from: player_id,
                to: new_host,
            });
        }

        if self.rule0_vetoed_by == Some(player_id) {
            self.rule0_vetoed_by = None;
        }
        if self.rule0_proposer == Some(player_id) {
            self.rule0_proposer = None;
        }

        if matches!(
            self.phase,
            RoomPhase::Rule0Negotiation | RoomPhase::ReadyCheck
        ) && self.seats.len() < MIN_COMMANDER_SEATS
        {
            self.clear_ready_flags();
            self.transition_phase(RoomPhase::Open);
        }

        Ok(self.host)
    }

    /// Moves from `Open` into `Rule0Negotiation` once `2..=6` players are seated.
    pub fn begin_rule0_negotiation(&mut self) -> Result<(), LobbyError> {
        if self.phase != RoomPhase::Open {
            return Err(LobbyError::InvalidPhase {
                expected: "open",
                actual: self.phase,
            });
        }
        self.ensure_valid_player_count()?;
        self.transition_phase(RoomPhase::Rule0Negotiation);
        Ok(())
    }

    /// Submits a Rule 0 proposal, resetting other seats' acceptance votes.
    pub fn propose_rule0(
        &mut self,
        proposer: PlayerId,
        agreement: Rule0Agreement,
    ) -> Result<(), LobbyError> {
        if !matches!(
            self.phase,
            RoomPhase::Open | RoomPhase::Rule0Negotiation | RoomPhase::ReadyCheck
        ) {
            return Err(LobbyError::InvalidPhase {
                expected: "open, rule0_negotiation, or ready_check",
                actual: self.phase,
            });
        }
        if self.seat(proposer).is_none() {
            return Err(LobbyError::PlayerNotFound(proposer));
        }
        if agreement.turn_timer_secs == 0 {
            return Err(LobbyError::InvalidRule0Proposal(
                "turn_timer_secs must be greater than zero".to_owned(),
            ));
        }
        if agreement.chess_clock_secs == 0 {
            return Err(LobbyError::InvalidRule0Proposal(
                "chess_clock_secs must be greater than zero".to_owned(),
            ));
        }

        self.rule0 = agreement.clone();
        self.rule0_proposer = Some(proposer);
        self.rule0_vetoed_by = None;
        for seat in &mut self.seats {
            seat.rule0_vote_accepted = seat.player_id == proposer;
            seat.ready = false;
        }
        if self.phase != RoomPhase::Rule0Negotiation {
            self.transition_phase(RoomPhase::Rule0Negotiation);
        }
        let _ = self.record_event(RoomEvent::Rule0Proposed {
            proposer,
            agreement,
        });
        Ok(())
    }

    /// Records a seat's accept (`true`) or veto (`false`) vote on the active Rule 0 proposal.
    ///
    /// Returns `true` when unanimous consensus is achieved across all seated players.
    pub fn vote_rule0(&mut self, player_id: PlayerId, accept: bool) -> Result<bool, LobbyError> {
        if !matches!(
            self.phase,
            RoomPhase::Rule0Negotiation | RoomPhase::ReadyCheck
        ) {
            return Err(LobbyError::InvalidPhase {
                expected: "rule0_negotiation or ready_check",
                actual: self.phase,
            });
        }
        let Some(seat) = self
            .seats
            .iter_mut()
            .find(|member| member.player_id == player_id)
        else {
            return Err(LobbyError::PlayerNotFound(player_id));
        };

        seat.rule0_vote_accepted = accept;
        if accept {
            if self.rule0_vetoed_by == Some(player_id) {
                self.rule0_vetoed_by = None;
            }
        } else {
            self.rule0_vetoed_by = Some(player_id);
            self.clear_ready_flags();
            if self.phase == RoomPhase::ReadyCheck {
                self.transition_phase(RoomPhase::Rule0Negotiation);
            }
        }

        let _ = self.record_event(RoomEvent::Rule0Voted {
            player_id,
            accepted: accept,
        });
        Ok(self.has_rule0_consensus())
    }

    /// Returns `true` iff `2..=6` players are seated, no veto is active, and all accepted.
    #[must_use]
    pub fn has_rule0_consensus(&self) -> bool {
        (MIN_COMMANDER_SEATS..=MAX_COMMANDER_SEATS).contains(&self.seats.len())
            && self.rule0_vetoed_by.is_none()
            && self.seats.iter().all(|seat| seat.rule0_vote_accepted)
    }

    /// Advances from `Rule0Negotiation` into `ReadyCheck` once consensus exists.
    pub fn advance_to_ready_check(&mut self) -> Result<(), LobbyError> {
        if self.phase != RoomPhase::Rule0Negotiation {
            return Err(LobbyError::InvalidPhase {
                expected: "rule0_negotiation",
                actual: self.phase,
            });
        }
        self.ensure_valid_player_count()?;
        if !self.has_rule0_consensus() {
            return Err(LobbyError::Rule0ConsensusRequired);
        }
        self.transition_phase(RoomPhase::ReadyCheck);
        Ok(())
    }

    /// Sets a player's ready state during `ReadyCheck` (or `Rule0Negotiation` with consensus).
    pub fn set_ready(&mut self, player_id: PlayerId, ready: bool) -> Result<(), LobbyError> {
        if !matches!(
            self.phase,
            RoomPhase::ReadyCheck | RoomPhase::Rule0Negotiation
        ) {
            return Err(LobbyError::InvalidPhase {
                expected: "ready_check or rule0_negotiation",
                actual: self.phase,
            });
        }
        if ready && !self.has_rule0_consensus() {
            return Err(LobbyError::Rule0ConsensusRequired);
        }
        let Some(seat) = self
            .seats
            .iter_mut()
            .find(|member| member.player_id == player_id)
        else {
            return Err(LobbyError::PlayerNotFound(player_id));
        };

        seat.ready = ready;
        let _ = self.record_event(RoomEvent::ReadyChanged { player_id, ready });
        Ok(())
    }

    /// Returns `true` when `2..=6` players are seated, connected, and marked ready.
    #[must_use]
    pub fn all_ready(&self) -> bool {
        (MIN_COMMANDER_SEATS..=MAX_COMMANDER_SEATS).contains(&self.seats.len())
            && self
                .seats
                .iter()
                .all(|seat| seat.ready && seat.connected && seat.rule0_vote_accepted)
    }

    /// Validates player cap, Rule 0 consensus, connectivity, and readiness, then starts play.
    pub fn start_match(&mut self) -> Result<(), LobbyError> {
        if self.phase != RoomPhase::ReadyCheck {
            return Err(LobbyError::InvalidPhase {
                expected: "ready_check",
                actual: self.phase,
            });
        }
        self.ensure_valid_player_count()?;
        if !self.has_rule0_consensus() {
            return Err(LobbyError::Rule0ConsensusRequired);
        }

        let disconnected: Vec<PlayerId> = self
            .seats
            .iter()
            .filter(|seat| !seat.connected)
            .map(|seat| seat.player_id)
            .collect();
        if !disconnected.is_empty() {
            return Err(LobbyError::SeatsDisconnected(disconnected));
        }

        let unready: Vec<PlayerId> = self
            .seats
            .iter()
            .filter(|seat| !seat.ready)
            .map(|seat| seat.player_id)
            .collect();
        if !unready.is_empty() {
            return Err(LobbyError::SeatsNotReady(unready));
        }

        let player_count = self.seats.len();
        let agreement = self.rule0.clone();
        self.transition_phase(RoomPhase::InMatch);
        let _ = self.record_event(RoomEvent::MatchStarted {
            player_count,
            agreement,
        });
        Ok(())
    }

    /// Transitions an active match into `PostGame`.
    pub fn finish_match(&mut self) -> Result<(), LobbyError> {
        if self.phase != RoomPhase::InMatch {
            return Err(LobbyError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        }
        self.transition_phase(RoomPhase::PostGame);
        let _ = self.record_event(RoomEvent::MatchFinished);
        Ok(())
    }

    /// Reopens a finished room back to `Open` and clears per-game vote/ready flags.
    pub fn reopen_lobby(&mut self) -> Result<(), LobbyError> {
        if self.phase != RoomPhase::PostGame {
            return Err(LobbyError::InvalidPhase {
                expected: "post_game",
                actual: self.phase,
            });
        }
        self.rule0_vetoed_by = None;
        self.rule0_proposer = None;
        for seat in &mut self.seats {
            seat.ready = false;
            seat.rule0_vote_accepted = false;
        }
        self.transition_phase(RoomPhase::Open);
        Ok(())
    }

    /// Marks a seated player disconnected.
    pub fn disconnect(&mut self, player_id: PlayerId) -> Result<(), LobbyError> {
        let Some(seat) = self
            .seats
            .iter_mut()
            .find(|member| member.player_id == player_id)
        else {
            return Err(LobbyError::PlayerNotFound(player_id));
        };
        if seat.connected {
            seat.connected = false;
            let _ = self.record_event(RoomEvent::PlayerDisconnected { player_id });
        }
        Ok(())
    }

    /// Marks a seated player connected again.
    pub fn reconnect(&mut self, player_id: PlayerId) -> Result<(), LobbyError> {
        let Some(seat) = self
            .seats
            .iter_mut()
            .find(|member| member.player_id == player_id)
        else {
            return Err(LobbyError::PlayerNotFound(player_id));
        };
        if !seat.connected {
            seat.connected = true;
            let _ = self.record_event(RoomEvent::PlayerReconnected { player_id });
        }
        Ok(())
    }

    fn ensure_valid_player_count(&self) -> Result<(), LobbyError> {
        let count = self.seats.len();
        if !(MIN_COMMANDER_SEATS..=MAX_COMMANDER_SEATS).contains(&count) {
            return Err(LobbyError::InvalidPlayerCount {
                count,
                min: MIN_COMMANDER_SEATS,
                max: MAX_COMMANDER_SEATS,
            });
        }
        Ok(())
    }

    fn clear_ready_flags(&mut self) {
        for seat in &mut self.seats {
            seat.ready = false;
        }
    }

    fn transition_phase(&mut self, next: RoomPhase) {
        let from = self.phase;
        if from != next {
            self.phase = next;
            let _ = self.record_event(RoomEvent::PhaseChanged { from, to: next });
        }
    }
}
