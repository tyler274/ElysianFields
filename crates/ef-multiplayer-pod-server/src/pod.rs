//! Authoritative 4-6p Commander pod server state machine with Rule-0 lock,
//! reconnect grace window, deterministic action sequencing, and hidden-info redaction.

use std::collections::BTreeMap;

use ef_commander_lobby::{PowerBracket, RoomPhase, Rule0Agreement};
use ef_interactive_duel::{InteractiveSession, PlayMode};
use ef_mtg_politics::{DealStatus, VoteOutcome, VoteProposal};
use ef_net_session_sync::{
    AuthoritativeSyncCoordinator, DEFAULT_CHECKPOINT_INTERVAL, DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
    DeltaOp, MAX_SYNC_COMMANDER_SEATS, MIN_SYNC_COMMANDER_SEATS, RedactedSeatState, SeatZoneState,
    SyncPacket, redact_seats_for_viewer, verify_redaction,
};
use ef_net_transport::{
    FramedPacket, POD_SEAT_COUNT, SERVER_SEAT_ID, TransportPayload, decode_frame, encode_frame,
};
use serde::{Deserialize, Serialize};

use crate::clock::{ClockConfig, ClockEvent, PodClock, TimeoutEliminationReason};
use crate::error::PodServerError;

/// Minimum supported seats in an authoritative Commander pod.
pub const MIN_POD_SEATS: usize = MIN_SYNC_COMMANDER_SEATS;

/// Maximum supported seats in an authoritative Commander pod.
pub const MAX_POD_SEATS: usize = MAX_SYNC_COMMANDER_SEATS;

/// Default deterministic seed for pod sessions.
pub const DEFAULT_POD_SEED: u64 = 2026_1226;

/// Default reconnect grace window in milliseconds (2 minutes).
pub const DEFAULT_RECONNECT_GRACE_MS: u64 = 120_000;

/// Exact byte length of a valid hex-encoded FNV-1a resume token.
pub const RESUME_TOKEN_HEX_LEN: usize = 16;

/// Canonical 64-bit FNV-1a hash re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64 as fnv1a_64_bytes;

/// Derives a deterministic 16-hex-character resume token bound to `(pod_id, seat_index, seed)`.
#[must_use]
pub fn derive_pod_resume_token(pod_id: &str, seat_index: usize, seed: u64) -> String {
    let mut material = Vec::with_capacity(pod_id.len() + 24);
    material.extend_from_slice(pod_id.as_bytes());
    material.push(0x1f);
    material.extend_from_slice(&(seat_index as u64).to_le_bytes());
    material.push(0x1f);
    material.extend_from_slice(&seed.to_le_bytes());
    format!("{:016x}", fnv1a_64_bytes(&material))
}

fn validate_token_format(seat: usize, token: &str) -> Result<(), PodServerError> {
    if token.is_empty() {
        return Err(PodServerError::InvalidToken {
            seat,
            reason: "empty token",
        });
    }
    if token.len() != RESUME_TOKEN_HEX_LEN {
        return Err(PodServerError::InvalidToken {
            seat,
            reason: "token must be exactly 16 lowercase hex characters",
        });
    }
    if !token
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(PodServerError::InvalidToken {
            seat,
            reason: "token contains non-lowercase-hex characters",
        });
    }
    Ok(())
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&a, &b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Configuration used to initialize a [`PodServer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodConfig {
    /// Unique pod identifier.
    pub pod_id: String,
    /// Target pod capacity (`4..=6`).
    pub capacity: usize,
    /// Deterministic seed governing tokens and bridged `InteractiveSession`.
    pub seed: u64,
    /// Reconnect grace window in milliseconds after seat disconnect.
    pub reconnect_grace_ms: u64,
    /// Broadcast delay in ticks enforced for spectators.
    pub spectator_delay_ticks: u32,
    /// Number of delta batches between automatic sync checkpoints.
    pub checkpoint_interval: usize,
    /// Initial Rule 0 table terms.
    pub initial_rule0: Rule0Agreement,
    /// Chess-clock and priority turn timer configuration.
    pub clock_config: ClockConfig,
}

fn validate_no_control_or_invisible(
    field: &'static str,
    value: &str,
    reject_empty: bool,
) -> Result<(), PodServerError> {
    if reject_empty && value.trim().is_empty() {
        return Err(PodServerError::InvalidIdentifier {
            field,
            reason: "must not be empty",
        });
    }
    if value
        .chars()
        .any(ef_core::spoiler_norm::is_control_or_invisible_char)
    {
        return Err(PodServerError::InvalidIdentifier {
            field,
            reason: "must not contain control or invisible/bidi characters",
        });
    }
    Ok(())
}

impl PodConfig {
    /// Builds a default configuration for a `capacity`-player (`4..=6`) pod.
    pub fn new(pod_id: impl Into<String>, capacity: usize) -> Result<Self, PodServerError> {
        let pod_id = pod_id.into();
        validate_no_control_or_invisible("pod_id", &pod_id, true)?;
        if !(MIN_POD_SEATS..=MAX_POD_SEATS).contains(&capacity) {
            return Err(PodServerError::InvalidSeatCount {
                count: capacity,
                min: MIN_POD_SEATS,
                max: MAX_POD_SEATS,
            });
        }
        Ok(Self {
            pod_id,
            capacity,
            seed: DEFAULT_POD_SEED,
            reconnect_grace_ms: DEFAULT_RECONNECT_GRACE_MS,
            spectator_delay_ticks: DEFAULT_SYNC_SPECTATOR_DELAY_TICKS,
            checkpoint_interval: DEFAULT_CHECKPOINT_INTERVAL,
            initial_rule0: Rule0Agreement::default(),
            clock_config: ClockConfig::default(),
        })
    }
}

/// Connectivity lifecycle for a seated player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatConnection {
    /// Seat is actively connected.
    Connected,
    /// Seat dropped offline and remains inside the reconnect grace window.
    Disconnected {
        /// Server timestamp (ms) when disconnect occurred.
        disconnected_at_ms: u64,
        /// Server sequence number at disconnect.
        last_seen_seq: u64,
    },
    /// Reconnect grace window expired; seat is forfeited and cannot resume.
    Expired {
        /// Server timestamp (ms) when grace expired.
        expired_at_ms: u64,
    },
}

/// Internal server seat record (never serialized directly to clients or spectators).
#[derive(Debug, Clone, PartialEq, Eq)]
struct InternalPodSeat {
    seat_index: usize,
    display_name: String,
    deck_name: String,
    commander_name: String,
    ready: bool,
    eliminated: bool,
    rule0_accepted: bool,
    connection: SeatConnection,
    resume_token: String,
    last_acked_seq: u64,
    reconnect_count: u32,
    auto_passes: u32,
}

/// Public seat summary safe to expose to all seats and spectators (contains zero tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicSeatSummary {
    /// Zero-based seat index.
    pub seat_index: usize,
    /// Player display name.
    pub display_name: String,
    /// Chosen deck title.
    pub deck_name: String,
    /// Commander name.
    pub commander_name: String,
    /// Whether the seat is ready to launch.
    pub ready: bool,
    /// Whether the seat has been eliminated.
    pub eliminated: bool,
    /// Whether the seat accepted the Rule 0 agreement.
    pub rule0_accepted: bool,
    /// Current connection state.
    pub connection: SeatConnection,
    /// Highest server sequence acknowledged by this seat.
    pub last_acked_seq: u64,
    /// Successful reconnect count for this seat.
    pub reconnect_count: u32,
    /// Number of times priority auto-passed on timeout for this seat.
    pub auto_passes: u32,
}

/// Simplified deal terms using pod seat indices (bridging `ef-mtg-politics::DealStatus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodDealTerms {
    /// Truce prohibiting attacks against counterparty through `until_turn`.
    NoAttackUntilTurn {
        /// Last turn covered by the truce.
        until_turn: u32,
    },
    /// Pact to vote for the same option index in a table vote.
    MutualVote {
        /// Matching [`VoteProposal::id`].
        proposal_id: String,
        /// Agreed option index.
        option_index: usize,
    },
}

/// Tracked table politics deal bridging `ef-mtg-politics::DealStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodDealRecord {
    /// Unique deal identifier inside this pod.
    pub deal_id: u64,
    /// Proposing seat index.
    pub proposer: usize,
    /// Counterparty seat index.
    pub counterparty: usize,
    /// Machine-checkable terms.
    pub terms: PodDealTerms,
    /// Lifecycle status from `ef-mtg-politics`.
    pub status: DealStatus,
    /// Turn when proposed.
    pub proposed_on_turn: u32,
    /// Offending seat if broken.
    pub breached_by: Option<usize>,
    /// Optional breach or context note.
    pub note: Option<String>,
}

/// Tracked CR 701.38 table vote bridging `ef-mtg-politics::{VoteProposal, VoteOutcome}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodVoteRecord {
    /// Proposal metadata from `ef-mtg-politics`.
    pub proposal: VoteProposal,
    /// Seat ballots recorded in submission order: `(seat_index, option_index, extra_votes)`.
    pub ballots: Vec<(usize, usize, u32)>,
    /// Running tally computed using `ef-mtg-politics::VoteOutcome`.
    pub outcome: VoteOutcome,
}

impl PodVoteRecord {
    fn recompute_outcome(&mut self) {
        let mut counts = vec![0u32; self.proposal.options.len()];
        for &(_seat, option_index, extra_votes) in &self.ballots {
            if let Some(slot) = counts.get_mut(option_index) {
                *slot = slot.saturating_add(1u32.saturating_add(extra_votes));
            }
        }
        let max_count = counts.iter().copied().max().unwrap_or(0);
        let winners: Vec<usize> = if max_count == 0 {
            Vec::new()
        } else {
            counts
                .iter()
                .enumerate()
                .filter_map(|(idx, &count)| (count == max_count).then_some(idx))
                .collect()
        };
        let is_tie = winners.len() > 1;
        self.outcome = VoteOutcome {
            counts,
            winners,
            is_tie,
        };
    }
}

/// Action submitted by a seated player during `RoomPhase::InMatch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodAction {
    /// Pass priority without modifying zones (keeps current turn order rotating).
    PassPriority,
    /// End the active seat's turn and advance to the next non-eliminated seat.
    EndTurn,
    /// Apply an authoritative batch of `ef-net-session-sync::DeltaOp` mutations.
    Delta {
        /// Tick advance recorded in the sync coordinator.
        tick_advance: u64,
        /// State delta operations.
        ops: Vec<DeltaOp>,
    },
    /// Step the bridged `ef-interactive-duel::InteractiveSession` (Commander mode).
    InteractiveStep {
        /// Legal action identifier accepted by `InteractiveSession::apply_action`.
        action_id: String,
    },
    /// Cast a ballot in an open table politics vote.
    CastVote {
        /// Target vote proposal ID.
        proposal_id: String,
        /// Chosen option index.
        option_index: usize,
        /// Extra votes granted by effects.
        extra_votes: u32,
    },
    /// Propose a turn-bounded politics deal to another seat.
    ProposeDeal {
        /// Target counterparty seat index.
        counterparty: usize,
        /// Structured deal terms.
        terms: PodDealTerms,
    },
    /// Accept a proposed politics deal as the designated counterparty.
    AcceptDeal {
        /// Target deal identifier.
        deal_id: u64,
    },
    /// Record a breach on an active politics deal.
    BreakDeal {
        /// Target deal identifier.
        deal_id: u64,
        /// Short breach description.
        note: String,
    },
}

/// Serializable server event appended to the pod's monotonic audit log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodEvent {
    /// A player joined a seat.
    SeatJoined {
        /// Joined seat index.
        seat: usize,
        /// Display name.
        display_name: String,
    },
    /// Rule 0 agreement was updated.
    Rule0Updated {
        /// Proposed power bracket.
        power_bracket: PowerBracket,
    },
    /// Rule 0 agreement was locked for the pod.
    Rule0Locked {
        /// Locked power bracket.
        power_bracket: PowerBracket,
    },
    /// Seat toggled its ready flag.
    SeatReadyChanged {
        /// Seat index.
        seat: usize,
        /// Updated ready state.
        ready: bool,
    },
    /// Match launched into `RoomPhase::InMatch`.
    MatchStarted {
        /// Number of seated players.
        player_count: usize,
        /// Power bracket locked for the match.
        power_bracket: PowerBracket,
    },
    /// A player action was sequenced.
    ActionApplied {
        /// Acting seat index.
        seat: usize,
        /// Concise action label.
        kind: String,
    },
    /// Priority auto-passed because the turn rope expired.
    TimeoutAutoPass {
        /// Timed-out seat index.
        seat: usize,
        /// Updated strike count.
        timeout_strikes: u8,
    },
    /// Seat was eliminated (timeout, grace expiry, or concession).
    SeatEliminated {
        /// Eliminated seat index.
        seat: usize,
        /// Reason string.
        reason: String,
    },
    /// Seat disconnected and entered the grace window.
    SeatDisconnected {
        /// Disconnected seat index.
        seat: usize,
        /// Server timestamp (ms).
        at_ms: u64,
    },
    /// Seat reconnected within its grace window with a verified token.
    SeatReconnected {
        /// Reconnected seat index.
        seat: usize,
        /// Server timestamp (ms).
        at_ms: u64,
    },
    /// Seat exceeded its reconnect grace window and forfeited.
    GraceExpired {
        /// Expired seat index.
        seat: usize,
        /// Server timestamp (ms).
        at_ms: u64,
    },
    /// Match concluded with `RoomPhase::PostGame`.
    MatchFinished {
        /// Winning seat index if exactly one remained.
        winner: Option<usize>,
    },
}

/// Event paired with its strictly monotonic 1-based sequence number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedPodEvent {
    /// Strictly increasing server sequence number.
    pub seq: u64,
    /// Server timestamp (ms) when logged.
    pub timestamp_ms: u64,
    /// Recorded event payload.
    pub event: PodEvent,
}

/// Token-verified client reconnect request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectRequest {
    /// Target pod identifier.
    pub pod_id: String,
    /// Seat attempting to resume.
    pub seat_index: usize,
    /// Highest server sequence number already applied by the client.
    pub last_seen_seq: u64,
    /// Deterministic 16-hex-char resume token issued during `join_seat`.
    pub resume_token: String,
}

/// Authoritative catch-up payload emitted upon successful reconnect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodCatchUpResponse {
    /// Pod identifier.
    pub pod_id: String,
    /// Reconnected seat index.
    pub seat_index: usize,
    /// Current server log head sequence.
    pub server_seq: u64,
    /// Authoritative sync state checksum.
    pub sync_checksum: u64,
    /// Redacted `ef-net-session-sync` catch-up packet scoped strictly to `seat_index`.
    pub sync_packet: SyncPacket,
    /// Ordered pod events strictly after `request.last_seen_seq`.
    pub missed_events: Vec<LoggedPodEvent>,
    /// Binary `ef-net-transport` framed bytes (present for 4-seat pods).
    pub framed_bytes: Option<Vec<u8>>,
}

/// Outcome returned by [`PodServer::submit_action`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResult {
    /// Monotonic sequence number assigned to this action.
    pub action_seq: u64,
    /// Seat that performed the action.
    pub acting_seat: usize,
    /// Active seat after the action settled.
    pub next_active_seat: usize,
    /// Turn number after the action settled.
    pub turn_number: u32,
    /// Authoritative sync checksum after the action.
    pub sync_checksum: u64,
    /// Number of `ef-net-transport` framed packets emitted for this action.
    pub framed_packets_emitted: usize,
    /// Total framed wire bytes emitted for this action.
    pub framed_bytes_emitted: usize,
    /// Narrative/stage/audio cues emitted (when bridged with `ef-interactive-duel`).
    pub emitted_cues: Vec<String>,
    /// Short summary describing the transition.
    pub summary: String,
}

/// Fog-of-war redacted snapshot safe to send to a single seat (`Some(seat)`) or spectator (`None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodView {
    /// Pod identifier.
    pub pod_id: String,
    /// Current pod lifecycle phase.
    pub phase: RoomPhase,
    /// Viewer seat (`None` for spectators).
    pub viewer_seat: Option<usize>,
    /// Currently active seat index.
    pub active_seat: usize,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Latest server event sequence number.
    pub server_seq: u64,
    /// Current server simulation timestamp (ms).
    pub server_time_ms: u64,
    /// Whether Rule 0 terms are locked.
    pub rule0_locked: bool,
    /// Locked or proposed Commander power bracket.
    pub power_bracket: PowerBracket,
    /// Authoritative sync state checksum.
    pub sync_checksum: u64,
    /// Public seat summaries (never contains resume tokens).
    pub seats: Vec<PublicSeatSummary>,
    /// Strictly redacted zone views (opponent hands, libraries, and face-down exiles removed).
    pub zones: Vec<RedactedSeatState>,
    /// Public table politics votes.
    pub active_votes: Vec<PodVoteRecord>,
    /// Public table politics deals.
    pub active_deals: Vec<PodDealRecord>,
    /// Whether the pod chess clock is paused.
    pub clock_paused: bool,
    /// Deterministic FNV-1a audit digest of the pod state.
    pub audit_digest: u64,
}

impl PodView {
    /// Returns `true` if `card_name` appears anywhere inside this redacted projection.
    #[must_use]
    pub fn exposes_card_name(&self, card_name: &str) -> bool {
        self.zones
            .iter()
            .any(|zone| zone.exposes_card_name(card_name))
    }

    /// Returns `true` if `secret_token` appears anywhere in the serialized view JSON.
    #[must_use]
    pub fn exposes_secret(&self, secret_token: &str) -> bool {
        if secret_token.is_empty() {
            return false;
        }
        serde_json::to_string(self).is_ok_and(|json| json.contains(secret_token))
    }
}

/// Summary metrics for one pod displayed by [`crate::PodDirectoryHost`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodSummary {
    /// Pod identifier.
    pub pod_id: String,
    /// Current room phase.
    pub phase: RoomPhase,
    /// Configured capacity (`4..=6`).
    pub capacity: usize,
    /// Number of currently seated players.
    pub seated_count: usize,
    /// Number of non-eliminated seats.
    pub alive_count: usize,
    /// Current or locked power bracket.
    pub power_bracket: PowerBracket,
    /// Whether Rule 0 is locked.
    pub rule0_locked: bool,
    /// Active seat index.
    pub active_seat: usize,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Latest server sequence number.
    pub server_seq: u64,
    /// Authoritative sync checksum.
    pub sync_checksum: u64,
    /// Deterministic FNV-1a audit digest.
    pub audit_digest: u64,
}

/// Authoritative 4-6p Commander pod server state machine.
#[derive(Debug, Clone)]
pub struct PodServer {
    config: PodConfig,
    phase: RoomPhase,
    rule0: Rule0Agreement,
    rule0_locked: bool,
    seats: BTreeMap<usize, InternalPodSeat>,
    zone_states: BTreeMap<usize, SeatZoneState>,
    sync: Option<AuthoritativeSyncCoordinator>,
    duel_session: Option<InteractiveSession>,
    clock: Option<PodClock>,
    spectators: BTreeMap<String, u64>,
    votes: BTreeMap<String, PodVoteRecord>,
    deals: BTreeMap<u64, PodDealRecord>,
    next_deal_id: u64,
    active_seat: usize,
    turn_number: u32,
    server_time_ms: u64,
    next_seq: u64,
    event_log: Vec<LoggedPodEvent>,
    framed_packets_emitted: usize,
    framed_bytes_emitted: usize,
    reconnects_succeeded: u32,
    reconnects_rejected: u32,
    grace_expirations: u32,
    timeouts_auto_passed: u32,
    timeout_eliminations: u32,
    redaction_checks_passed: u32,
}

impl PodServer {
    /// Creates a fresh open pod server validated against `config`.
    pub fn new(config: PodConfig) -> Result<Self, PodServerError> {
        validate_no_control_or_invisible("pod_id", &config.pod_id, true)?;
        if !(MIN_POD_SEATS..=MAX_POD_SEATS).contains(&config.capacity) {
            return Err(PodServerError::InvalidSeatCount {
                count: config.capacity,
                min: MIN_POD_SEATS,
                max: MAX_POD_SEATS,
            });
        }
        config.clock_config.validate()?;
        if config.initial_rule0.turn_timer_secs == 0 || config.initial_rule0.chess_clock_secs == 0 {
            return Err(PodServerError::InvalidClockConfig(
                "rule0 timers must be greater than zero",
            ));
        }
        let rule0 = config.initial_rule0.clone();
        Ok(Self {
            config,
            phase: RoomPhase::Open,
            rule0,
            rule0_locked: false,
            seats: BTreeMap::new(),
            zone_states: BTreeMap::new(),
            sync: None,
            duel_session: None,
            clock: None,
            spectators: BTreeMap::new(),
            votes: BTreeMap::new(),
            deals: BTreeMap::new(),
            next_deal_id: 1,
            active_seat: 0,
            turn_number: 1,
            server_time_ms: 0,
            next_seq: 0,
            event_log: Vec::new(),
            framed_packets_emitted: 0,
            framed_bytes_emitted: 0,
            reconnects_succeeded: 0,
            reconnects_rejected: 0,
            grace_expirations: 0,
            timeouts_auto_passed: 0,
            timeout_eliminations: 0,
            redaction_checks_passed: 0,
        })
    }

    /// Returns the pod identifier.
    #[must_use]
    pub fn pod_id(&self) -> &str {
        &self.config.pod_id
    }

    /// Returns the configured seat capacity (`4..=6`).
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.config.capacity
    }

    /// Returns the current lifecycle phase.
    #[must_use]
    pub const fn phase(&self) -> RoomPhase {
        self.phase
    }

    /// Returns the active or locked Rule 0 agreement.
    #[must_use]
    pub const fn rule0(&self) -> &Rule0Agreement {
        &self.rule0
    }

    /// Returns `true` once Rule 0 terms have been locked.
    #[must_use]
    pub const fn is_rule0_locked(&self) -> bool {
        self.rule0_locked
    }

    /// Returns the current active seat index.
    #[must_use]
    pub const fn active_seat(&self) -> usize {
        self.active_seat
    }

    /// Returns the current 1-based turn number.
    #[must_use]
    pub const fn turn_number(&self) -> u32 {
        self.turn_number
    }

    /// Returns the current monotonic server sequence number (`0` before any events).
    #[must_use]
    pub const fn server_seq(&self) -> u64 {
        self.next_seq
    }

    /// Returns the current server timestamp in milliseconds.
    #[must_use]
    pub const fn server_time_ms(&self) -> u64 {
        self.server_time_ms
    }

    /// Returns total `ef-net-transport` framed packets emitted by this pod.
    #[must_use]
    pub const fn framed_packets_emitted(&self) -> usize {
        self.framed_packets_emitted
    }

    /// Returns total `ef-net-transport` framed wire bytes emitted by this pod.
    #[must_use]
    pub const fn framed_bytes_emitted(&self) -> usize {
        self.framed_bytes_emitted
    }

    /// Returns successful reconnect count.
    #[must_use]
    pub const fn reconnects_succeeded(&self) -> u32 {
        self.reconnects_succeeded
    }

    /// Returns rejected reconnect attempt count.
    #[must_use]
    pub const fn reconnects_rejected(&self) -> u32 {
        self.reconnects_rejected
    }

    /// Returns count of seats expired past the reconnect grace window.
    #[must_use]
    pub const fn grace_expirations(&self) -> u32 {
        self.grace_expirations
    }

    /// Returns count of priority auto-passes caused by turn timer expiry.
    #[must_use]
    pub const fn timeouts_auto_passed(&self) -> u32 {
        self.timeouts_auto_passed
    }

    /// Returns count of seats eliminated due to timeout.
    #[must_use]
    pub const fn timeout_eliminations(&self) -> u32 {
        self.timeout_eliminations
    }

    /// Returns count of redaction verifications passed.
    #[must_use]
    pub const fn redaction_checks_passed(&self) -> u32 {
        self.redaction_checks_passed
    }

    /// Returns the authoritative sync checksum (or `0` prior to match launch).
    #[must_use]
    pub fn sync_checksum(&self) -> u64 {
        self.sync
            .as_ref()
            .map_or(0, AuthoritativeSyncCoordinator::authoritative_checksum)
    }

    /// Returns read-only access to the pod clock once the match has started.
    #[must_use]
    pub const fn clock(&self) -> Option<&PodClock> {
        self.clock.as_ref()
    }

    /// Returns read-only access to the bridged `InteractiveSession` once started.
    #[must_use]
    pub const fn duel_session(&self) -> Option<&InteractiveSession> {
        self.duel_session.as_ref()
    }

    /// Seats a player at `seat_index` and returns their private deterministic resume token.
    pub fn join_seat(
        &mut self,
        seat_index: usize,
        display_name: impl Into<String>,
        deck_name: impl Into<String>,
        commander_name: impl Into<String>,
        mut zones: SeatZoneState,
    ) -> Result<String, PodServerError> {
        if !matches!(
            self.phase,
            RoomPhase::Open | RoomPhase::Rule0Negotiation | RoomPhase::ReadyCheck
        ) {
            return Err(PodServerError::InvalidPhase {
                expected: "open, rule0_negotiation, or ready_check",
                actual: self.phase,
            });
        }
        if seat_index >= self.config.capacity {
            return Err(PodServerError::SeatOutOfRange {
                seat: seat_index,
                capacity: self.config.capacity,
            });
        }
        if self.seats.contains_key(&seat_index) {
            return Err(PodServerError::SeatAlreadyOccupied { seat: seat_index });
        }
        if self.seats.len() >= self.config.capacity {
            return Err(PodServerError::PodFull {
                pod_id: self.config.pod_id.clone(),
                capacity: self.config.capacity,
            });
        }

        let name = display_name.into();
        let deck = deck_name.into();
        let commander = commander_name.into();
        validate_no_control_or_invisible("display_name", &name, false)?;
        validate_no_control_or_invisible("deck_name", &deck, false)?;
        validate_no_control_or_invisible("commander_name", &commander, false)?;
        let token = derive_pod_resume_token(&self.config.pod_id, seat_index, self.config.seed);
        zones.seat_index = seat_index;
        zones.display_name = name.clone();

        let _ = self.seats.insert(
            seat_index,
            InternalPodSeat {
                seat_index,
                display_name: name.clone(),
                deck_name: deck,
                commander_name: commander,
                ready: false,
                eliminated: false,
                rule0_accepted: false,
                connection: SeatConnection::Connected,
                resume_token: token.clone(),
                last_acked_seq: 0,
                reconnect_count: 0,
                auto_passes: 0,
            },
        );
        let _ = self.zone_states.insert(seat_index, zones);

        if self.seats.len() == self.config.capacity && self.phase == RoomPhase::Open {
            self.phase = RoomPhase::Rule0Negotiation;
        }
        let _ = self.record_event(PodEvent::SeatJoined {
            seat: seat_index,
            display_name: name,
        });
        Ok(token)
    }

    /// Updates the Rule 0 proposal before it is locked, clearing prior acceptance votes.
    pub fn propose_rule0(&mut self, agreement: Rule0Agreement) -> Result<(), PodServerError> {
        if self.rule0_locked {
            return Err(PodServerError::Rule0Locked {
                pod_id: self.config.pod_id.clone(),
            });
        }
        if !matches!(self.phase, RoomPhase::Open | RoomPhase::Rule0Negotiation) {
            return Err(PodServerError::InvalidPhase {
                expected: "open or rule0_negotiation",
                actual: self.phase,
            });
        }
        if agreement.turn_timer_secs == 0 || agreement.chess_clock_secs == 0 {
            return Err(PodServerError::InvalidClockConfig(
                "rule0 timers must be greater than zero",
            ));
        }
        self.rule0 = agreement.clone();
        for seat in self.seats.values_mut() {
            seat.rule0_accepted = false;
            seat.ready = false;
        }
        if self.seats.len() >= 2 {
            self.phase = RoomPhase::Rule0Negotiation;
        }
        let _ = self.record_event(PodEvent::Rule0Updated {
            power_bracket: agreement.power_bracket,
        });
        Ok(())
    }

    /// Records a seat's vote on the current Rule 0 agreement.
    pub fn vote_rule0(&mut self, seat: usize, accepted: bool) -> Result<bool, PodServerError> {
        if self.rule0_locked {
            return Err(PodServerError::Rule0Locked {
                pod_id: self.config.pod_id.clone(),
            });
        }
        if !matches!(self.phase, RoomPhase::Open | RoomPhase::Rule0Negotiation) {
            return Err(PodServerError::InvalidPhase {
                expected: "open or rule0_negotiation",
                actual: self.phase,
            });
        }
        let Some(member) = self.seats.get_mut(&seat) else {
            return Err(PodServerError::SeatNotOccupied { seat });
        };
        member.rule0_accepted = accepted;
        let consensus = self.has_rule0_consensus();
        Ok(consensus)
    }

    /// Returns `true` when every seat is filled and has accepted Rule 0.
    #[must_use]
    pub fn has_rule0_consensus(&self) -> bool {
        self.seats.len() == self.config.capacity
            && self.seats.values().all(|seat| seat.rule0_accepted)
    }

    /// Locks the Rule 0 bracket and transitions into `RoomPhase::ReadyCheck`.
    pub fn lock_rule0(&mut self) -> Result<PowerBracket, PodServerError> {
        if self.rule0_locked {
            return Err(PodServerError::Rule0Locked {
                pod_id: self.config.pod_id.clone(),
            });
        }
        if !self.has_rule0_consensus() {
            return Err(PodServerError::Rule0ConsensusRequired {
                pod_id: self.config.pod_id.clone(),
            });
        }
        self.rule0_locked = true;
        self.phase = RoomPhase::ReadyCheck;
        let bracket = self.rule0.power_bracket;
        let _ = self.record_event(PodEvent::Rule0Locked {
            power_bracket: bracket,
        });
        Ok(bracket)
    }

    /// Marks a seated player ready (or unready) during `RoomPhase::ReadyCheck`.
    pub fn set_ready(&mut self, seat: usize, ready: bool) -> Result<(), PodServerError> {
        if self.phase != RoomPhase::ReadyCheck {
            return Err(PodServerError::InvalidPhase {
                expected: "ready_check",
                actual: self.phase,
            });
        }
        let Some(member) = self.seats.get_mut(&seat) else {
            return Err(PodServerError::SeatNotOccupied { seat });
        };
        member.ready = ready;
        let _ = self.record_event(PodEvent::SeatReadyChanged { seat, ready });
        Ok(())
    }

    /// Launches the match once Rule 0 is locked and every seated player is connected and ready.
    pub fn start_match(&mut self) -> Result<u64, PodServerError> {
        if self.phase != RoomPhase::ReadyCheck {
            return Err(PodServerError::InvalidPhase {
                expected: "ready_check",
                actual: self.phase,
            });
        }
        if !self.rule0_locked {
            return Err(PodServerError::Rule0ConsensusRequired {
                pod_id: self.config.pod_id.clone(),
            });
        }
        let unready_seats: Vec<usize> = self
            .seats
            .iter()
            .filter_map(|(&idx, seat)| {
                (!seat.ready || !matches!(seat.connection, SeatConnection::Connected))
                    .then_some(idx)
            })
            .collect();
        if !unready_seats.is_empty() {
            return Err(PodServerError::NotAllSeatsReady { unready_seats });
        }

        let ordered_zones: Vec<SeatZoneState> = self.zone_states.values().cloned().collect();
        let mut sync = AuthoritativeSyncCoordinator::new(
            self.config.pod_id.clone(),
            ordered_zones,
            self.config.spectator_delay_ticks,
            self.config.checkpoint_interval,
        )?
        .with_power_bracket(self.rule0.power_bracket)
        .with_room_phase(RoomPhase::InMatch);

        let checkpoint_packets = sync.emit_full_checkpoint()?;
        for pkt in &checkpoint_packets {
            self.frame_if_four_player(SERVER_SEAT_ID, pkt)?;
        }

        let seat_indices: Vec<usize> = self.seats.keys().copied().collect();
        let clock = PodClock::new(&seat_indices, self.config.clock_config)?;
        let duel = InteractiveSession::new(PlayMode::Commander, self.config.seed)?;

        self.active_seat = seat_indices[0];
        self.turn_number = 1;
        self.sync = Some(sync);
        self.clock = Some(clock);
        self.duel_session = Some(duel);
        self.phase = RoomPhase::InMatch;

        let seq = self.record_event(PodEvent::MatchStarted {
            player_count: seat_indices.len(),
            power_bracket: self.rule0.power_bracket,
        });
        for seat in self.seats.values_mut() {
            seat.last_acked_seq = seq;
        }
        Ok(seq)
    }

    /// Registers a delayed public spectator.
    pub fn register_spectator(
        &mut self,
        spectator_id: impl Into<String>,
    ) -> Result<(), PodServerError> {
        let id = spectator_id.into();
        validate_no_control_or_invisible("spectator_id", &id, true)?;
        let _ = self.spectators.insert(id, self.server_time_ms);
        Ok(())
    }

    /// Opens a table politics vote (`ef-mtg-politics::VoteProposal`).
    pub fn open_vote(&mut self, proposal: VoteProposal) -> Result<(), PodServerError> {
        if self.phase != RoomPhase::InMatch {
            return Err(PodServerError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        }
        if proposal.options.is_empty() {
            return Err(PodServerError::VoteError(
                "vote proposal must contain at least one option".to_owned(),
            ));
        }
        let counts = vec![0u32; proposal.options.len()];
        let id = proposal.id.clone();
        let _ = self.votes.insert(
            id,
            PodVoteRecord {
                proposal,
                ballots: Vec::new(),
                outcome: VoteOutcome {
                    counts,
                    winners: Vec::new(),
                    is_tie: false,
                },
            },
        );
        Ok(())
    }

    /// Pauses the pod chess clock.
    pub fn pause_clock(&mut self) -> Result<(), PodServerError> {
        let Some(clock) = self.clock.as_mut() else {
            return Err(PodServerError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        };
        clock.pause();
        Ok(())
    }

    /// Resumes the pod chess clock.
    pub fn resume_clock(&mut self) -> Result<(), PodServerError> {
        let Some(clock) = self.clock.as_mut() else {
            return Err(PodServerError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        };
        clock.resume();
        Ok(())
    }

    /// Submits and deterministically sequences a player action.
    pub fn submit_action(
        &mut self,
        seat: usize,
        action: PodAction,
    ) -> Result<ActionResult, PodServerError> {
        if self.phase != RoomPhase::InMatch {
            return Err(PodServerError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        }
        self.ensure_seat_can_act(seat)?;

        let requires_turn_priority = matches!(
            action,
            PodAction::PassPriority
                | PodAction::EndTurn
                | PodAction::Delta { .. }
                | PodAction::InteractiveStep { .. }
        );
        if requires_turn_priority && seat != self.active_seat {
            return Err(PodServerError::NotActiveSeat {
                expected: self.active_seat,
                got: seat,
            });
        }

        let packets_before = self.framed_packets_emitted;
        let bytes_before = self.framed_bytes_emitted;
        let mut emitted_cues = Vec::new();
        let (kind_label, summary, advance_turn) = match action {
            PodAction::PassPriority => (
                "pass_priority",
                format!("seat {seat} passed priority"),
                true,
            ),
            PodAction::EndTurn => ("end_turn", format!("seat {seat} ended turn"), true),
            PodAction::Delta { tick_advance, ops } => {
                let op_count = ops.len();
                self.apply_sync_delta_and_zones(tick_advance, ops)?;
                (
                    "delta",
                    format!("seat {seat} applied {op_count} delta ops"),
                    false,
                )
            }
            PodAction::InteractiveStep { action_id } => {
                let Some(duel) = self.duel_session.as_mut() else {
                    return Err(PodServerError::InvalidPhase {
                        expected: "in_match",
                        actual: self.phase,
                    });
                };
                let outcome = duel.apply_action(&action_id)?;
                emitted_cues.extend(outcome.emitted_cues);
                ("interactive_step", outcome.summary, false)
            }
            PodAction::CastVote {
                proposal_id,
                option_index,
                extra_votes,
            } => {
                let Some(vote) = self.votes.get_mut(&proposal_id) else {
                    return Err(PodServerError::VoteError(format!(
                        "unknown proposal '{proposal_id}'"
                    )));
                };
                if option_index >= vote.proposal.options.len() {
                    return Err(PodServerError::VoteError(format!(
                        "option index {option_index} out of bounds"
                    )));
                }
                if vote.ballots.iter().any(|&(voter, _, _)| voter == seat) {
                    return Err(PodServerError::VoteError(format!(
                        "seat {seat} already voted on '{proposal_id}'"
                    )));
                }
                vote.ballots.push((seat, option_index, extra_votes));
                vote.recompute_outcome();
                (
                    "cast_vote",
                    format!("seat {seat} voted on '{proposal_id}'"),
                    false,
                )
            }
            PodAction::ProposeDeal {
                counterparty,
                terms,
            } => {
                if counterparty == seat {
                    return Err(PodServerError::DealError(
                        "cannot propose a deal to self".to_owned(),
                    ));
                }
                if !self.seats.contains_key(&counterparty) {
                    return Err(PodServerError::SeatNotOccupied { seat: counterparty });
                }
                let deal_id = self.next_deal_id;
                self.next_deal_id = self.next_deal_id.saturating_add(1);
                let _ = self.deals.insert(
                    deal_id,
                    PodDealRecord {
                        deal_id,
                        proposer: seat,
                        counterparty,
                        terms,
                        status: DealStatus::Proposed,
                        proposed_on_turn: self.turn_number,
                        breached_by: None,
                        note: None,
                    },
                );
                (
                    "propose_deal",
                    format!("seat {seat} proposed deal#{deal_id} to seat {counterparty}"),
                    false,
                )
            }
            PodAction::AcceptDeal { deal_id } => {
                let Some(deal) = self.deals.get_mut(&deal_id) else {
                    return Err(PodServerError::DealError(format!("unknown deal#{deal_id}")));
                };
                if deal.counterparty != seat {
                    return Err(PodServerError::DealError(format!(
                        "only counterparty seat {} may accept deal#{deal_id}",
                        deal.counterparty
                    )));
                }
                if deal.status != DealStatus::Proposed {
                    return Err(PodServerError::DealError(format!(
                        "deal#{deal_id} is not proposed"
                    )));
                }
                deal.status = DealStatus::Active;
                (
                    "accept_deal",
                    format!("seat {seat} accepted deal#{deal_id}"),
                    false,
                )
            }
            PodAction::BreakDeal { deal_id, note } => {
                let Some(deal) = self.deals.get_mut(&deal_id) else {
                    return Err(PodServerError::DealError(format!("unknown deal#{deal_id}")));
                };
                if deal.proposer != seat && deal.counterparty != seat {
                    return Err(PodServerError::DealError(format!(
                        "seat {seat} is not a party to deal#{deal_id}"
                    )));
                }
                if deal.status != DealStatus::Active {
                    return Err(PodServerError::DealError(format!(
                        "deal#{deal_id} is not active"
                    )));
                }
                deal.status = DealStatus::Broken;
                deal.breached_by = Some(seat);
                deal.note = Some(note);
                (
                    "break_deal",
                    format!("seat {seat} broke deal#{deal_id}"),
                    false,
                )
            }
        };

        if let Some(clock) = self.clock.as_mut() {
            clock.on_action_completed(seat)?;
        }

        if advance_turn {
            self.advance_to_next_alive_seat();
        }

        let seq = self.record_event(PodEvent::ActionApplied {
            seat,
            kind: kind_label.to_owned(),
        });
        if let Some(member) = self.seats.get_mut(&seat) {
            member.last_acked_seq = seq;
        }

        Ok(ActionResult {
            action_seq: seq,
            acting_seat: seat,
            next_active_seat: self.active_seat,
            turn_number: self.turn_number,
            sync_checksum: self.sync_checksum(),
            framed_packets_emitted: self.framed_packets_emitted - packets_before,
            framed_bytes_emitted: self.framed_bytes_emitted - bytes_before,
            emitted_cues,
            summary,
        })
    }

    /// Advances server time by `dt_ms`, expiring overdue disconnects and ticking the active clock.
    pub fn tick_clock(&mut self, dt_ms: u64) -> Result<Vec<ClockEvent>, PodServerError> {
        if self.phase != RoomPhase::InMatch {
            return Err(PodServerError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        }
        self.server_time_ms = self.server_time_ms.saturating_add(dt_ms);
        let mut events = Vec::new();

        // Sweep disconnected seats whose reconnect grace window has elapsed.
        let expired_seats: Vec<usize> = self
            .seats
            .iter()
            .filter_map(|(&idx, seat)| match seat.connection {
                SeatConnection::Disconnected {
                    disconnected_at_ms, ..
                } if self.server_time_ms.saturating_sub(disconnected_at_ms)
                    > self.config.reconnect_grace_ms =>
                {
                    Some(idx)
                }
                _ => None,
            })
            .collect();

        for seat_idx in expired_seats {
            self.expire_seat_grace(seat_idx);
        }

        if self.phase != RoomPhase::InMatch {
            return Ok(events);
        }

        let current_active = self.active_seat;
        let clock_event = if let Some(clock) = self.clock.as_mut() {
            clock.tick(current_active, dt_ms)?
        } else {
            ClockEvent::None
        };

        match clock_event {
            ClockEvent::AutoPassTimeout {
                seat,
                timeout_strikes,
                ..
            } => {
                self.timeouts_auto_passed = self.timeouts_auto_passed.saturating_add(1);
                if let Some(member) = self.seats.get_mut(&seat) {
                    member.auto_passes = member.auto_passes.saturating_add(1);
                }
                let _ = self.record_event(PodEvent::TimeoutAutoPass {
                    seat,
                    timeout_strikes,
                });
                self.advance_to_next_alive_seat();
            }
            ClockEvent::EliminatedOnTimeout { seat, reason } => {
                self.timeout_eliminations = self.timeout_eliminations.saturating_add(1);
                let reason_str = match reason {
                    TimeoutEliminationReason::ChessClockExpired => "chess_clock_expired",
                    TimeoutEliminationReason::OvertimeStrikesExceeded => {
                        "overtime_strikes_exceeded"
                    }
                };
                self.eliminate_seat(seat, reason_str);
            }
            ClockEvent::None
            | ClockEvent::RopeWarning { .. }
            | ClockEvent::ExtensionConsumed { .. } => {}
        }
        events.push(clock_event);
        Ok(events)
    }

    /// Disconnects `seat`, starting its reconnect grace window.
    pub fn disconnect_seat(&mut self, seat: usize) -> Result<u64, PodServerError> {
        let current_seq = self.next_seq;
        let now = self.server_time_ms;
        let Some(member) = self.seats.get_mut(&seat) else {
            return Err(PodServerError::SeatNotOccupied { seat });
        };
        if member.eliminated {
            return Err(PodServerError::SeatEliminated { seat });
        }
        if matches!(member.connection, SeatConnection::Expired { .. }) {
            return Err(PodServerError::ReconnectGraceExpired {
                seat,
                disconnected_ms: self.config.reconnect_grace_ms.saturating_add(1),
                grace_window_ms: self.config.reconnect_grace_ms,
            });
        }
        // Preserve the original disconnect timestamp on duplicate disconnects so clients
        // cannot indefinitely extend the reconnect grace window.
        if matches!(member.connection, SeatConnection::Disconnected { .. }) {
            return Ok(current_seq);
        }
        member.connection = SeatConnection::Disconnected {
            disconnected_at_ms: now,
            last_seen_seq: current_seq,
        };
        if let Some(sync) = self.sync.as_mut() {
            sync.disconnect_seat(seat)?;
        }
        if self.config.capacity <= POD_SEAT_COUNT {
            let notice = FramedPacket::new(
                seat as u8,
                current_seq,
                member.last_acked_seq,
                TransportPayload::DisconnectNotice {
                    seat_index: seat,
                    last_seq: current_seq,
                },
            )?;
            let encoded = encode_frame(&notice)?;
            let _ = decode_frame(&encoded)?;
            self.framed_packets_emitted = self.framed_packets_emitted.saturating_add(1);
            self.framed_bytes_emitted = self.framed_bytes_emitted.saturating_add(encoded.len());
        }
        Ok(self.record_event(PodEvent::SeatDisconnected { seat, at_ms: now }))
    }

    /// Verifies a reconnect token + grace window and returns a strictly redacted catch-up payload.
    pub fn reconnect_seat(
        &mut self,
        request: &ReconnectRequest,
    ) -> Result<PodCatchUpResponse, PodServerError> {
        if request.pod_id != self.config.pod_id {
            self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
            return Err(PodServerError::PodMismatch {
                expected: self.config.pod_id.clone(),
                actual: request.pod_id.clone(),
            });
        }

        let seat = request.seat_index;
        if let Err(err) = validate_token_format(seat, &request.resume_token) {
            self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
            return Err(err);
        }

        let Some(member_snapshot) = self.seats.get(&seat).cloned() else {
            self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
            return Err(PodServerError::SeatNotOccupied { seat });
        };

        match member_snapshot.connection {
            SeatConnection::Expired { .. } => {
                self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
                return Err(PodServerError::ReconnectGraceExpired {
                    seat,
                    disconnected_ms: self.config.reconnect_grace_ms.saturating_add(1),
                    grace_window_ms: self.config.reconnect_grace_ms,
                });
            }
            SeatConnection::Disconnected {
                disconnected_at_ms, ..
            } => {
                let elapsed = self.server_time_ms.saturating_sub(disconnected_at_ms);
                if elapsed > self.config.reconnect_grace_ms {
                    self.expire_seat_grace(seat);
                    self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
                    return Err(PodServerError::ReconnectGraceExpired {
                        seat,
                        disconnected_ms: elapsed,
                        grace_window_ms: self.config.reconnect_grace_ms,
                    });
                }
            }
            SeatConnection::Connected => {}
        }

        if member_snapshot.eliminated {
            self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
            return Err(PodServerError::SeatEliminated { seat });
        }

        if !constant_time_eq(
            member_snapshot.resume_token.as_bytes(),
            request.resume_token.as_bytes(),
        ) {
            self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
            return Err(PodServerError::InvalidToken {
                seat,
                reason: "token mismatch",
            });
        }

        if request.last_seen_seq > self.next_seq {
            self.reconnects_rejected = self.reconnects_rejected.saturating_add(1);
            return Err(PodServerError::SequenceAhead {
                seat,
                claimed_seq: request.last_seen_seq,
                server_seq: self.next_seq,
            });
        }

        let sync_packet = if let Some(sync) = self.sync.as_mut() {
            sync.reconnect_seat(seat)?
        } else {
            return Err(PodServerError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        };

        let authoritative = self.ordered_authoritative_zones();
        verify_redaction(&authoritative, Some(seat), &sync_packet.views, false)?;
        self.redaction_checks_passed = self.redaction_checks_passed.saturating_add(1);

        let framed_bytes = if self.config.capacity <= POD_SEAT_COUNT {
            let packet = FramedPacket::new(
                SERVER_SEAT_ID,
                sync_packet.envelope.seq,
                request.last_seen_seq,
                TransportPayload::SyncFrame(sync_packet.clone()),
            )?;
            let encoded = encode_frame(&packet)?;
            let _ = decode_frame(&encoded)?;
            self.framed_packets_emitted = self.framed_packets_emitted.saturating_add(1);
            self.framed_bytes_emitted = self.framed_bytes_emitted.saturating_add(encoded.len());
            Some(encoded)
        } else {
            None
        };

        let missed_events: Vec<LoggedPodEvent> = self
            .event_log
            .iter()
            .filter(|entry| entry.seq > request.last_seen_seq)
            .cloned()
            .collect();

        let now = self.server_time_ms;
        let seq = self.record_event(PodEvent::SeatReconnected { seat, at_ms: now });
        if let Some(member) = self.seats.get_mut(&seat) {
            member.connection = SeatConnection::Connected;
            member.reconnect_count = member.reconnect_count.saturating_add(1);
            member.last_acked_seq = seq;
        }
        self.reconnects_succeeded = self.reconnects_succeeded.saturating_add(1);

        Ok(PodCatchUpResponse {
            pod_id: self.config.pod_id.clone(),
            seat_index: seat,
            server_seq: seq,
            sync_checksum: sync_packet.envelope.state_checksum,
            sync_packet,
            missed_events,
            framed_bytes,
        })
    }

    /// Produces a strictly redacted [`PodView`] for a seated player (`own_hand` visible only to self).
    pub fn seat_view(&mut self, seat: usize) -> Result<PodView, PodServerError> {
        if !self.seats.contains_key(&seat) {
            return Err(PodServerError::SeatNotOccupied { seat });
        }
        self.build_redacted_view(Some(seat))
    }

    /// Produces a strictly redacted [`PodView`] for a registered spectator (zero hands or libraries).
    pub fn spectator_view(&mut self, spectator_id: &str) -> Result<PodView, PodServerError> {
        if !self.spectators.contains_key(spectator_id) {
            return Err(PodServerError::SpectatorNotFound {
                spectator_id: spectator_id.to_owned(),
            });
        }
        self.build_redacted_view(None)
    }

    /// Returns a compact summary row for directory host listings.
    #[must_use]
    pub fn summary(&self) -> PodSummary {
        PodSummary {
            pod_id: self.config.pod_id.clone(),
            phase: self.phase,
            capacity: self.config.capacity,
            seated_count: self.seats.len(),
            alive_count: self.alive_seat_indices().len(),
            power_bracket: self.rule0.power_bracket,
            rule0_locked: self.rule0_locked,
            active_seat: self.active_seat,
            turn_number: self.turn_number,
            server_seq: self.next_seq,
            sync_checksum: self.sync_checksum(),
            audit_digest: self.audit_digest(),
        }
    }

    /// Computes a deterministic 64-bit FNV-1a audit digest across the entire authoritative pod state.
    #[must_use]
    pub fn audit_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(512);
        buf.extend_from_slice(self.config.pod_id.as_bytes());
        buf.push(0x1f);
        buf.extend_from_slice(&(self.config.capacity as u64).to_le_bytes());
        buf.extend_from_slice(&self.config.seed.to_le_bytes());
        buf.extend_from_slice(&self.config.reconnect_grace_ms.to_le_bytes());
        buf.extend_from_slice(format!("{:?}", self.phase).as_bytes());
        buf.extend_from_slice(format!("{:?}", self.rule0.power_bracket).as_bytes());
        buf.push(u8::from(self.rule0_locked));
        buf.extend_from_slice(&(self.active_seat as u64).to_le_bytes());
        buf.extend_from_slice(&self.turn_number.to_le_bytes());
        buf.extend_from_slice(&self.server_time_ms.to_le_bytes());
        buf.extend_from_slice(&self.next_seq.to_le_bytes());
        buf.extend_from_slice(&self.sync_checksum().to_le_bytes());
        for (&idx, seat) in &self.seats {
            buf.extend_from_slice(&(idx as u64).to_le_bytes());
            buf.extend_from_slice(seat.display_name.as_bytes());
            buf.push(u8::from(seat.ready));
            buf.push(u8::from(seat.eliminated));
            buf.push(u8::from(seat.rule0_accepted));
            buf.extend_from_slice(&seat.reconnect_count.to_le_bytes());
            buf.extend_from_slice(&seat.auto_passes.to_le_bytes());
        }
        if let Some(clock) = &self.clock {
            clock.write_digest_bytes(&mut buf);
        }
        buf.extend_from_slice(&(self.event_log.len() as u64).to_le_bytes());
        buf.extend_from_slice(&self.reconnects_succeeded.to_le_bytes());
        buf.extend_from_slice(&self.reconnects_rejected.to_le_bytes());
        buf.extend_from_slice(&self.grace_expirations.to_le_bytes());
        buf.extend_from_slice(&self.timeouts_auto_passed.to_le_bytes());
        buf.extend_from_slice(&self.timeout_eliminations.to_le_bytes());
        fnv1a_64_bytes(&buf)
    }

    fn build_redacted_view(&mut self, viewer: Option<usize>) -> Result<PodView, PodServerError> {
        let authoritative = self.ordered_authoritative_zones();
        let zones = redact_seats_for_viewer(&authoritative, viewer);
        verify_redaction(&authoritative, viewer, &zones, false)?;
        self.redaction_checks_passed = self.redaction_checks_passed.saturating_add(1);

        let seats = self
            .seats
            .values()
            .map(|seat| PublicSeatSummary {
                seat_index: seat.seat_index,
                display_name: seat.display_name.clone(),
                deck_name: seat.deck_name.clone(),
                commander_name: seat.commander_name.clone(),
                ready: seat.ready,
                eliminated: seat.eliminated,
                rule0_accepted: seat.rule0_accepted,
                connection: seat.connection,
                last_acked_seq: seat.last_acked_seq,
                reconnect_count: seat.reconnect_count,
                auto_passes: seat.auto_passes,
            })
            .collect();

        Ok(PodView {
            pod_id: self.config.pod_id.clone(),
            phase: self.phase,
            viewer_seat: viewer,
            active_seat: self.active_seat,
            turn_number: self.turn_number,
            server_seq: self.next_seq,
            server_time_ms: self.server_time_ms,
            rule0_locked: self.rule0_locked,
            power_bracket: self.rule0.power_bracket,
            sync_checksum: self.sync_checksum(),
            seats,
            zones,
            active_votes: self.votes.values().cloned().collect(),
            active_deals: self.deals.values().cloned().collect(),
            clock_paused: self.clock.as_ref().is_some_and(PodClock::is_paused),
            audit_digest: self.audit_digest(),
        })
    }

    fn ordered_authoritative_zones(&self) -> Vec<SeatZoneState> {
        self.zone_states.values().cloned().collect()
    }

    fn apply_sync_delta_and_zones(
        &mut self,
        tick_advance: u64,
        ops: Vec<DeltaOp>,
    ) -> Result<(), PodServerError> {
        let Some(sync) = self.sync.as_mut() else {
            return Err(PodServerError::InvalidPhase {
                expected: "in_match",
                actual: self.phase,
            });
        };
        let packets = sync.apply_delta(tick_advance, ops.clone())?;
        for op in &ops {
            apply_delta_to_zone_map(&mut self.zone_states, op);
        }
        for pkt in &packets {
            self.frame_if_four_player(SERVER_SEAT_ID, pkt)?;
        }
        Ok(())
    }

    fn frame_if_four_player(
        &mut self,
        seat_id: u8,
        packet: &SyncPacket,
    ) -> Result<(), PodServerError> {
        if self.config.capacity > POD_SEAT_COUNT {
            return Ok(());
        }
        let framed = FramedPacket::new(
            seat_id,
            packet.envelope.seq,
            0,
            TransportPayload::SyncFrame(packet.clone()),
        )?;
        let encoded = encode_frame(&framed)?;
        let _ = decode_frame(&encoded)?;
        self.framed_packets_emitted = self.framed_packets_emitted.saturating_add(1);
        self.framed_bytes_emitted = self.framed_bytes_emitted.saturating_add(encoded.len());
        Ok(())
    }

    fn ensure_seat_can_act(&self, seat: usize) -> Result<(), PodServerError> {
        let Some(member) = self.seats.get(&seat) else {
            return Err(PodServerError::SeatNotOccupied { seat });
        };
        if member.eliminated {
            return Err(PodServerError::SeatEliminated { seat });
        }
        if !matches!(member.connection, SeatConnection::Connected) {
            return Err(PodServerError::SeatNotConnected { seat });
        }
        Ok(())
    }

    fn alive_seat_indices(&self) -> Vec<usize> {
        self.seats
            .iter()
            .filter_map(|(&idx, seat)| (!seat.eliminated).then_some(idx))
            .collect()
    }

    fn advance_to_next_alive_seat(&mut self) {
        let alive = self.alive_seat_indices();
        if alive.is_empty() {
            return;
        }
        let next = alive
            .iter()
            .copied()
            .find(|&idx| idx > self.active_seat)
            .unwrap_or_else(|| {
                self.turn_number = self.turn_number.saturating_add(1);
                alive[0]
            });
        self.active_seat = next;
    }

    fn expire_seat_grace(&mut self, seat: usize) {
        let now = self.server_time_ms;
        if let Some(member) = self.seats.get_mut(&seat)
            && !matches!(member.connection, SeatConnection::Expired { .. })
        {
            member.connection = SeatConnection::Expired { expired_at_ms: now };
            self.grace_expirations = self.grace_expirations.saturating_add(1);
            let _ = self.record_event(PodEvent::GraceExpired { seat, at_ms: now });
            self.eliminate_seat(seat, "reconnect_grace_expired");
        }
    }

    fn eliminate_seat(&mut self, seat: usize, reason: &str) {
        let mut newly_eliminated = false;
        if let Some(member) = self.seats.get_mut(&seat)
            && !member.eliminated
        {
            member.eliminated = true;
            newly_eliminated = true;
        }
        if !newly_eliminated {
            return;
        }
        if let Some(clock) = self.clock.as_mut() {
            let _ = clock.mark_eliminated(seat);
        }
        let _ = self.record_event(PodEvent::SeatEliminated {
            seat,
            reason: reason.to_owned(),
        });

        let alive = self.alive_seat_indices();
        if alive.len() <= 1 {
            self.phase = RoomPhase::PostGame;
            let _ = self.record_event(PodEvent::MatchFinished {
                winner: alive.first().copied(),
            });
        } else if self.active_seat == seat {
            self.advance_to_next_alive_seat();
        }
    }

    fn record_event(&mut self, event: PodEvent) -> u64 {
        self.next_seq = self.next_seq.saturating_add(1);
        let seq = self.next_seq;
        self.event_log.push(LoggedPodEvent {
            seq,
            timestamp_ms: self.server_time_ms,
            event,
        });
        seq
    }
}

fn apply_delta_to_zone_map(zones: &mut BTreeMap<usize, SeatZoneState>, op: &DeltaOp) {
    match op {
        DeltaOp::DrawCard { seat, card } => {
            if let Some(z) = zones.get_mut(seat) {
                remove_first(&mut z.library, card);
                z.hand.push(card.clone());
            }
        }
        DeltaOp::CastSpell { seat, card } => {
            if let Some(z) = zones.get_mut(seat) {
                remove_first(&mut z.hand, card);
                z.stack.push(card.clone());
            }
        }
        DeltaOp::CastCommander { seat, card } => {
            if let Some(z) = zones.get_mut(seat) {
                remove_first(&mut z.command_zone, card);
                z.stack.push(card.clone());
                z.commander_tax = z.commander_tax.saturating_add(2);
            }
        }
        DeltaOp::ResolvePermanent { seat, card } => {
            if let Some(z) = zones.get_mut(seat) {
                remove_first(&mut z.stack, card);
                z.battlefield.push(card.clone());
            }
        }
        DeltaOp::DestroyToGraveyard { seat, card } => {
            if let Some(z) = zones.get_mut(seat) {
                remove_first(&mut z.battlefield, card);
                z.graveyard.push(card.clone());
            }
        }
        DeltaOp::ExileFaceUp { seat, card } => {
            if let Some(z) = zones.get_mut(seat) {
                remove_first(&mut z.battlefield, card);
                remove_first(&mut z.graveyard, card);
                remove_first(&mut z.hand, card);
                z.exile_face_up.push(card.clone());
            }
        }
        DeltaOp::ExileFaceDown { seat, card } => {
            if let Some(z) = zones.get_mut(seat) {
                remove_first(&mut z.library, card);
                remove_first(&mut z.hand, card);
                z.exile_face_down.push(card.clone());
            }
        }
        DeltaOp::AdjustLife { seat, delta } => {
            if let Some(z) = zones.get_mut(seat) {
                z.life = z.life.saturating_add(*delta);
            }
        }
        DeltaOp::AdvanceTurn { .. } => {}
    }
}

fn remove_first(list: &mut Vec<String>, target: &str) {
    if let Some(pos) = list.iter().position(|item| item == target) {
        let _ = list.remove(pos);
    }
}
