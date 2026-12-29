//! Typed error definitions for the authoritative Commander pod server.

use ef_commander_lobby::RoomPhase;
use ef_interactive_duel::InteractiveError;
use ef_net_session_sync::SyncError;
use ef_net_transport::TransportError;
use thiserror::Error;

/// Typed errors emitted by [`crate::PodServer`], [`crate::PodClock`], and [`crate::PodDirectoryHost`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PodServerError {
    /// Pod capacity fell outside the supported `4..=6` Commander range.
    #[error("invalid pod capacity {count}: expected {min}..={max}")]
    InvalidSeatCount {
        /// Requested pod capacity.
        count: usize,
        /// Minimum allowed seats.
        min: usize,
        /// Maximum allowed seats.
        max: usize,
    },
    /// Pod already has all seats filled.
    #[error("pod '{pod_id}' is full (capacity {capacity})")]
    PodFull {
        /// Identifier of the full pod.
        pod_id: String,
        /// Configured capacity of the pod.
        capacity: usize,
    },
    /// Referenced seat index is outside `0..capacity`.
    #[error("seat {seat} out of range for pod capacity {capacity}")]
    SeatOutOfRange {
        /// Offending seat index.
        seat: usize,
        /// Pod capacity.
        capacity: usize,
    },
    /// Attempted to occupy a seat that is already taken.
    #[error("seat {seat} is already occupied")]
    SeatAlreadyOccupied {
        /// Occupied seat index.
        seat: usize,
    },
    /// Referenced seat has not been joined by a player.
    #[error("seat {seat} is not occupied")]
    SeatNotOccupied {
        /// Empty seat index.
        seat: usize,
    },
    /// Operation required an actively connected seat.
    #[error("seat {seat} is not connected")]
    SeatNotConnected {
        /// Disconnected or expired seat index.
        seat: usize,
    },
    /// Operation is disallowed for an eliminated seat.
    #[error("seat {seat} has already been eliminated")]
    SeatEliminated {
        /// Eliminated seat index.
        seat: usize,
    },
    /// Operation is not permitted in the current room lifecycle phase.
    #[error("invalid pod phase {actual:?}: expected {expected}")]
    InvalidPhase {
        /// Human-readable description of accepted phases.
        expected: &'static str,
        /// Actual phase observed.
        actual: RoomPhase,
    },
    /// Rule 0 terms have already been locked and cannot be mutated.
    #[error("rule 0 agreement for pod '{pod_id}' is locked")]
    Rule0Locked {
        /// Pod identifier.
        pod_id: String,
    },
    /// Attempted to launch match before unanimous Rule 0 acceptance.
    #[error("unanimous rule 0 consensus is required before starting pod '{pod_id}'")]
    Rule0ConsensusRequired {
        /// Pod identifier.
        pod_id: String,
    },
    /// Attempted to start a match while one or more seats were not ready.
    #[error("cannot start match: seats not ready: {unready_seats:?}")]
    NotAllSeatsReady {
        /// Seats that have not marked ready.
        unready_seats: Vec<usize>,
    },
    /// Turn-taking action was submitted by a seat that does not currently hold priority.
    #[error("seat {got} does not hold active turn priority (expected seat {expected})")]
    NotActiveSeat {
        /// Current active seat.
        expected: usize,
        /// Acting seat that attempted the command.
        got: usize,
    },
    /// Reconnect request targeted a different pod identifier.
    #[error("reconnect pod mismatch: expected '{expected}', got '{actual}'")]
    PodMismatch {
        /// Authoritative pod identifier.
        expected: String,
        /// Pod identifier supplied by the client request.
        actual: String,
    },
    /// Reconnect resume token was malformed or failed constant-time verification.
    #[error("invalid resume token for seat {seat}: {reason}")]
    InvalidToken {
        /// Seat attempting to reconnect.
        seat: usize,
        /// Reason the token was rejected.
        reason: &'static str,
    },
    /// Disconnected seat exceeded its reconnect grace window and can no longer resume.
    #[error(
        "reconnect grace window expired for seat {seat}: disconnected {disconnected_ms}ms > limit {grace_window_ms}ms"
    )]
    ReconnectGraceExpired {
        /// Expired seat index.
        seat: usize,
        /// Elapsed milliseconds since disconnect.
        disconnected_ms: u64,
        /// Configured grace window in milliseconds.
        grace_window_ms: u64,
    },
    /// Client claimed a sequence number newer than the server's authoritative log head.
    #[error("seat {seat} claimed sequence {claimed_seq} ahead of server head {server_seq}")]
    SequenceAhead {
        /// Reconnecting seat index.
        seat: usize,
        /// Client-reported sequence number.
        claimed_seq: u64,
        /// Current server sequence number.
        server_seq: u64,
    },
    /// Requested pod identifier does not exist in the directory host.
    #[error("pod '{pod_id}' not found")]
    PodNotFound {
        /// Missing pod identifier.
        pod_id: String,
    },
    /// Attempted to register a pod with an identifier already in use.
    #[error("duplicate pod id '{pod_id}'")]
    DuplicatePodId {
        /// Colliding pod identifier.
        pod_id: String,
    },
    /// Requested spectator identifier is not registered with this pod.
    #[error("spectator '{spectator_id}' not found")]
    SpectatorNotFound {
        /// Missing spectator identifier.
        spectator_id: String,
    },
    /// Clock configuration violated safety invariants (e.g., zero reserve or zero turn window).
    #[error("invalid clock configuration: {0}")]
    InvalidClockConfig(&'static str),
    /// Submitted pod action failed domain validation.
    #[error("invalid pod action: {0}")]
    InvalidAction(&'static str),
    /// Multiplayer table vote validation failure.
    #[error("vote error: {0}")]
    VoteError(String),
    /// Identifier or display metadata was empty or contained control/invisible characters.
    #[error("invalid {field}: {reason}")]
    InvalidIdentifier {
        /// Offending field name.
        field: &'static str,
        /// Pure-ASCII validation failure reason.
        reason: &'static str,
    },
    /// Multiplayer table deal validation failure.
    #[error("deal error: {0}")]
    DealError(String),
    /// Underlying `ef-net-session-sync` failure.
    #[error(transparent)]
    Sync(#[from] SyncError),
    /// Underlying `ef-net-transport` framing or validation failure.
    #[error(transparent)]
    Transport(#[from] TransportError),
    /// Underlying `ef-interactive-duel` session failure.
    #[error(transparent)]
    Interactive(#[from] InteractiveError),
    /// Serialization or deserialization error.
    #[error("serialization error: {0}")]
    Serialization(String),
}
