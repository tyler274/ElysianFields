//! Wire envelopes, per-seat redaction projections, delta operations, and typed sync errors.

use ef_commander_lobby::{DEFAULT_SPECTATOR_DELAY_TICKS, MAX_COMMANDER_SEATS, RoomPhase};
use ef_match_controller::fnv1a_64;
use ef_net_commander::BetrayalModeFlag;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum seated players supported by the Commander session sync coordinator.
pub const MIN_SYNC_COMMANDER_SEATS: usize = 4;

/// Maximum seated players supported by the Commander session sync coordinator.
pub const MAX_SYNC_COMMANDER_SEATS: usize = MAX_COMMANDER_SEATS;

/// Default tick delay enforced before spectator sync frames become eligible.
pub const DEFAULT_SYNC_SPECTATOR_DELAY_TICKS: u32 = DEFAULT_SPECTATOR_DELAY_TICKS;

/// Default number of delta batches between automatic authoritative checkpoints.
pub const DEFAULT_CHECKPOINT_INTERVAL: usize = 4;

/// Classification of an authoritative multiplayer session synchronization envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncEnvelopeKind {
    /// Complete seat-redacted snapshot establishing a baseline sequence and checksum.
    FullCheckpoint,
    /// Incremental redacted state mutation batch advancing the sequence by one.
    DeltaEvent,
    /// Checkpoint plus delta tail delivered to a seat resuming after disconnect.
    ReconnectCatchUp,
    /// Full authoritative resync emitted after detecting client checksum divergence.
    DesyncRecovery,
    /// Delay-gated, fully redacted frame delivered to a drop-in spectator.
    SpectatorDelayed,
}

/// Compact metadata envelope wrapping every authoritative sync transmission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSyncEnvelope {
    /// Strictly monotonic server-assigned sequence number.
    pub seq: u64,
    /// Classification of the enclosed sync payload.
    pub kind: SyncEnvelopeKind,
    /// Intended player seat index, or `None` for spectator broadcasts.
    pub recipient_seat: Option<usize>,
    /// Deterministic FNV-1a checksum of the authoritative server state.
    pub state_checksum: u64,
    /// Must always be `true` for envelopes targeting a seat or spectator.
    pub hidden_zones_redacted: bool,
    /// Deterministic FNV-1a digest of the redacted payload transmitted to the recipient.
    pub payload_digest: u64,
    /// Number of delta operations included in this payload.
    pub delta_ops_count: u32,
}

impl SessionSyncEnvelope {
    /// Returns `true` when this envelope targets a spectator rather than a seated player.
    #[must_use]
    pub const fn is_spectator(&self) -> bool {
        self.recipient_seat.is_none() || matches!(self.kind, SyncEnvelopeKind::SpectatorDelayed)
    }

    /// Validates monotonicity, redaction flags, and checksum alignment against server expectations.
    pub fn validate_against(
        &self,
        expected_prev_seq: Option<u64>,
        authoritative_checksum: u64,
    ) -> Result<(), SyncError> {
        if let Some(prev) = expected_prev_seq
            && self.seq <= prev
        {
            return Err(SyncError::SequenceRegression {
                expected_after: prev,
                got: self.seq,
            });
        }
        if !self.hidden_zones_redacted {
            return Err(SyncError::UnredactedHiddenZone {
                recipient_seat: self.recipient_seat,
                leaked_owner_seat: self.recipient_seat.unwrap_or(0),
                zone: "envelope".to_owned(),
                card_name: "<flag_unredacted>".to_owned(),
            });
        }
        if self.state_checksum != authoritative_checksum {
            return Err(SyncError::ChecksumMismatch {
                seat: self.recipient_seat,
                expected: authoritative_checksum,
                got: self.state_checksum,
            });
        }
        Ok(())
    }
}

/// Typed errors raised by the authoritative session sync protocol and coordinator.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SyncError {
    /// Room was configured outside the supported `4..=6` Commander seat range.
    #[error("invalid seat count {count}: expected {min}..={max}")]
    InvalidSeatCount {
        /// Provided seat count.
        count: usize,
        /// Minimum allowed seats.
        min: usize,
        /// Maximum allowed seats.
        max: usize,
    },
    /// Referenced seat index does not exist in this room.
    #[error("unknown seat index {seat} (room has {seat_count} seats)")]
    UnknownSeat {
        /// Invalid seat index.
        seat: usize,
        /// Total seated players.
        seat_count: usize,
    },
    /// Referenced spectator identifier is not registered in this room.
    #[error("unknown spectator '{spectator_id}'")]
    UnknownSpectator {
        /// Missing spectator identifier.
        spectator_id: String,
    },
    /// Operation required a connected seat that is currently offline.
    #[error("seat {seat} is currently disconnected")]
    SeatDisconnected {
        /// Offline seat index.
        seat: usize,
    },
    /// Envelope sequence failed to strictly advance beyond the prior sequence number.
    #[error("sequence regression: expected seq > {expected_after}, got {got}")]
    SequenceRegression {
        /// Prior observed sequence number.
        expected_after: u64,
        /// Rejecting envelope sequence number.
        got: u64,
    },
    /// Client or envelope checksum diverged from the authoritative server state checksum.
    #[error("checksum mismatch for seat {seat:?}: expected {expected:#018x}, got {got:#018x}")]
    ChecksumMismatch {
        /// Seat associated with the check, or `None` for spectators.
        seat: Option<usize>,
        /// Authoritative server checksum.
        expected: u64,
        /// Observed client or envelope checksum.
        got: u64,
    },
    /// Room or seat identifier was empty or contained control/invisible characters.
    #[error("invalid {field}: {reason}")]
    InvalidIdentifier {
        /// Offending field name.
        field: &'static str,
        /// Pure-ASCII reason string.
        reason: &'static str,
    },
    /// Projection attempted to expose a hidden zone card to an unauthorized viewer.
    #[error(
        "unredacted hidden zone '{zone}' leaked card '{card_name}' from seat {leaked_owner_seat} to recipient {recipient_seat:?}"
    )]
    UnredactedHiddenZone {
        /// Viewer receiving the invalid payload.
        recipient_seat: Option<usize>,
        /// Seat owning the leaked hidden card.
        leaked_owner_seat: usize,
        /// Zone category where the leak occurred.
        zone: String,
        /// Leaked card name or marker.
        card_name: String,
    },
    /// Spectator attempted to read a frame before the broadcast delay window elapsed.
    #[error(
        "spectator '{spectator_id}' delay violation: frame tick {frame_tick} + delay {delay_ticks} > current tick {current_tick}"
    )]
    SpectatorDelayViolation {
        /// Spectator identifier.
        spectator_id: String,
        /// Requested snapshot tick.
        frame_tick: u64,
        /// Current authoritative simulation tick.
        current_tick: u64,
        /// Enforced delay in ticks.
        delay_ticks: u32,
    },
    /// Reconnect requested catch-up without an available authoritative checkpoint.
    #[error("no checkpoint available to catch up seat {seat}")]
    NoCheckpointAvailable {
        /// Seat requesting reconnect catch-up.
        seat: usize,
    },
    /// Canonical serialization failed while building a report or digest.
    #[error("serialization failed: {0}")]
    SerializationFailed(String),
}

/// Authoritative server-side zone snapshot for a single Commander seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatZoneState {
    /// Zero-based seat index inside the pod.
    pub seat_index: usize,
    /// Player display name.
    pub display_name: String,
    /// Current life total.
    pub life: i32,
    /// Current commander tax counter.
    pub commander_tax: u32,
    /// Public battlefield permanents.
    pub battlefield: Vec<String>,
    /// Public graveyard cards.
    pub graveyard: Vec<String>,
    /// Public face-up exiled cards.
    pub exile_face_up: Vec<String>,
    /// Public command-zone cards.
    pub command_zone: Vec<String>,
    /// Public stack entries controlled by this seat.
    pub stack: Vec<String>,
    /// Private hand cards (visible strictly to `seat_index`).
    pub hand: Vec<String>,
    /// Private library order (hidden from every seat and public spectator).
    pub library: Vec<String>,
    /// Private face-down exiled cards (hidden from opponents and spectators).
    pub exile_face_down: Vec<String>,
}

impl SeatZoneState {
    /// Creates a fresh Commander seat state with 40 life and empty zones.
    #[must_use]
    pub fn new(seat_index: usize, display_name: impl Into<String>) -> Self {
        Self {
            seat_index,
            display_name: display_name.into(),
            life: 40,
            commander_tax: 0,
            battlefield: Vec::new(),
            graveyard: Vec::new(),
            exile_face_up: Vec::new(),
            command_zone: Vec::new(),
            stack: Vec::new(),
            hand: Vec::new(),
            library: Vec::new(),
            exile_face_down: Vec::new(),
        }
    }

    fn write_canonical_bytes(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.seat_index as u64).to_le_bytes());
        write_str(out, &self.display_name);
        out.extend_from_slice(&self.life.to_le_bytes());
        out.extend_from_slice(&self.commander_tax.to_le_bytes());
        write_str_slice(out, &self.battlefield);
        write_str_slice(out, &self.graveyard);
        write_str_slice(out, &self.exile_face_up);
        write_str_slice(out, &self.command_zone);
        write_str_slice(out, &self.stack);
        write_str_slice(out, &self.hand);
        write_str_slice(out, &self.library);
        write_str_slice(out, &self.exile_face_down);
    }
}

/// Fog-of-war redacted seat projection safe to transmit to a specific seat or spectator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedSeatState {
    /// Zero-based seat index represented by this view.
    pub seat_index: usize,
    /// Player display name.
    pub display_name: String,
    /// `true` strictly when `recipient_seat == Some(seat_index)`.
    pub is_self: bool,
    /// Current life total.
    pub life: i32,
    /// Current commander tax counter.
    pub commander_tax: u32,
    /// Public battlefield permanents.
    pub battlefield: Vec<String>,
    /// Public graveyard cards.
    pub graveyard: Vec<String>,
    /// Public face-up exiled cards.
    pub exile_face_up: Vec<String>,
    /// Public command-zone cards.
    pub command_zone: Vec<String>,
    /// Public stack entries controlled by this seat.
    pub stack: Vec<String>,
    /// Public hand card count.
    pub hand_count: usize,
    /// Public remaining library count.
    pub library_count: usize,
    /// Public face-down exiled card count.
    pub exile_face_down_count: usize,
    /// Viewer's own hand contents; strictly `None` for opponents and public spectators.
    pub own_hand: Option<Vec<String>>,
}

impl RedactedSeatState {
    /// Returns `true` if `card_name` appears anywhere inside this redacted projection.
    #[must_use]
    pub fn exposes_card_name(&self, card_name: &str) -> bool {
        self.exposes_in_public_zones(card_name)
            || self
                .own_hand
                .as_ref()
                .is_some_and(|hand| hand.iter().any(|c| c == card_name))
    }

    /// Returns `true` if `card_name` appears in any public zone of this projection.
    #[must_use]
    pub fn exposes_in_public_zones(&self, card_name: &str) -> bool {
        self.battlefield.iter().any(|c| c == card_name)
            || self.graveyard.iter().any(|c| c == card_name)
            || self.exile_face_up.iter().any(|c| c == card_name)
            || self.command_zone.iter().any(|c| c == card_name)
            || self.stack.iter().any(|c| c == card_name)
    }

    fn write_canonical_bytes(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.seat_index as u64).to_le_bytes());
        write_str(out, &self.display_name);
        out.push(u8::from(self.is_self));
        out.extend_from_slice(&self.life.to_le_bytes());
        out.extend_from_slice(&self.commander_tax.to_le_bytes());
        write_str_slice(out, &self.battlefield);
        write_str_slice(out, &self.graveyard);
        write_str_slice(out, &self.exile_face_up);
        write_str_slice(out, &self.command_zone);
        write_str_slice(out, &self.stack);
        out.extend_from_slice(&(self.hand_count as u64).to_le_bytes());
        out.extend_from_slice(&(self.library_count as u64).to_le_bytes());
        out.extend_from_slice(&(self.exile_face_down_count as u64).to_le_bytes());
        match &self.own_hand {
            Some(hand) => {
                out.push(1);
                write_str_slice(out, hand);
            }
            None => out.push(0),
        }
    }
}

/// Authoritative delta operation applied to a Commander room state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeltaOp {
    /// Moves `card` from `seat`'s library into its private hand.
    DrawCard {
        /// Acting seat index.
        seat: usize,
        /// Drawn card name.
        card: String,
    },
    /// Moves `card` from `seat`'s hand onto the public stack.
    CastSpell {
        /// Acting seat index.
        seat: usize,
        /// Cast card name.
        card: String,
    },
    /// Casts a commander from `seat`'s command zone onto the public stack and increments tax.
    CastCommander {
        /// Acting seat index.
        seat: usize,
        /// Commander card name.
        card: String,
    },
    /// Moves `card` from `seat`'s stack onto the public battlefield.
    ResolvePermanent {
        /// Acting seat index.
        seat: usize,
        /// Resolved permanent name.
        card: String,
    },
    /// Moves `card` from `seat`'s battlefield into its public graveyard.
    DestroyToGraveyard {
        /// Owning seat index.
        seat: usize,
        /// Destroyed card name.
        card: String,
    },
    /// Exiles `card` face up for `seat`.
    ExileFaceUp {
        /// Owning seat index.
        seat: usize,
        /// Exiled card name.
        card: String,
    },
    /// Exiles `card` face down for `seat` (hidden from opponents and spectators).
    ExileFaceDown {
        /// Owning seat index.
        seat: usize,
        /// Secret exiled card name.
        card: String,
    },
    /// Adjusts `seat`'s life total by `delta`.
    AdjustLife {
        /// Target seat index.
        seat: usize,
        /// Signed life change.
        delta: i32,
    },
    /// Advances the active turn seat and turn counter.
    AdvanceTurn {
        /// Next active seat index.
        active_seat: usize,
        /// New 1-based turn counter.
        turn_number: u32,
    },
}

impl DeltaOp {
    /// Projects this authoritative delta op into a viewer-safe redacted delta op.
    #[must_use]
    pub fn redact_for_viewer(&self, viewer: Option<usize>) -> RedactedDeltaOp {
        match self {
            Self::DrawCard { seat, card } => RedactedDeltaOp::DrawCard {
                seat: *seat,
                card: (viewer == Some(*seat)).then(|| card.clone()),
            },
            Self::CastSpell { seat, card } => RedactedDeltaOp::CastSpell {
                seat: *seat,
                card: card.clone(),
            },
            Self::CastCommander { seat, card } => RedactedDeltaOp::CastCommander {
                seat: *seat,
                card: card.clone(),
            },
            Self::ResolvePermanent { seat, card } => RedactedDeltaOp::ResolvePermanent {
                seat: *seat,
                card: card.clone(),
            },
            Self::DestroyToGraveyard { seat, card } => RedactedDeltaOp::DestroyToGraveyard {
                seat: *seat,
                card: card.clone(),
            },
            Self::ExileFaceUp { seat, card } => RedactedDeltaOp::ExileFaceUp {
                seat: *seat,
                card: card.clone(),
            },
            Self::ExileFaceDown { seat, .. } => RedactedDeltaOp::ExileFaceDown {
                seat: *seat,
                card: None,
            },
            Self::AdjustLife { seat, delta } => RedactedDeltaOp::AdjustLife {
                seat: *seat,
                delta: *delta,
            },
            Self::AdvanceTurn {
                active_seat,
                turn_number,
            } => RedactedDeltaOp::AdvanceTurn {
                active_seat: *active_seat,
                turn_number: *turn_number,
            },
        }
    }
}

/// Viewer-safe delta operation transmitted inside [`SyncPacket`] payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactedDeltaOp {
    /// Card draw; card name is `None` for opponents and spectators.
    DrawCard {
        /// Acting seat index.
        seat: usize,
        /// Drawn card name visible strictly to the drawing seat.
        card: Option<String>,
    },
    /// Public spell cast onto the stack.
    CastSpell {
        /// Acting seat index.
        seat: usize,
        /// Cast card name.
        card: String,
    },
    /// Public commander cast from command zone.
    CastCommander {
        /// Acting seat index.
        seat: usize,
        /// Commander card name.
        card: String,
    },
    /// Public permanent resolution onto battlefield.
    ResolvePermanent {
        /// Acting seat index.
        seat: usize,
        /// Resolved permanent name.
        card: String,
    },
    /// Public destruction into graveyard.
    DestroyToGraveyard {
        /// Owning seat index.
        seat: usize,
        /// Destroyed card name.
        card: String,
    },
    /// Public face-up exile.
    ExileFaceUp {
        /// Owning seat index.
        seat: usize,
        /// Exiled card name.
        card: String,
    },
    /// Face-down exile; card name is always redacted (`None`).
    ExileFaceDown {
        /// Owning seat index.
        seat: usize,
        /// Always `None` for non-owners and spectators.
        card: Option<String>,
    },
    /// Public life total adjustment.
    AdjustLife {
        /// Target seat index.
        seat: usize,
        /// Signed life change.
        delta: i32,
    },
    /// Public turn progression.
    AdvanceTurn {
        /// Next active seat index.
        active_seat: usize,
        /// New 1-based turn counter.
        turn_number: u32,
    },
}

impl RedactedDeltaOp {
    fn write_canonical_bytes(&self, out: &mut Vec<u8>) {
        match self {
            Self::DrawCard { seat, card } => {
                out.push(1);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                write_opt_str(out, card.as_deref());
            }
            Self::CastSpell { seat, card } => {
                out.push(2);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                write_str(out, card);
            }
            Self::CastCommander { seat, card } => {
                out.push(3);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                write_str(out, card);
            }
            Self::ResolvePermanent { seat, card } => {
                out.push(4);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                write_str(out, card);
            }
            Self::DestroyToGraveyard { seat, card } => {
                out.push(5);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                write_str(out, card);
            }
            Self::ExileFaceUp { seat, card } => {
                out.push(6);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                write_str(out, card);
            }
            Self::ExileFaceDown { seat, card } => {
                out.push(7);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                write_opt_str(out, card.as_deref());
            }
            Self::AdjustLife { seat, delta } => {
                out.push(8);
                out.extend_from_slice(&(*seat as u64).to_le_bytes());
                out.extend_from_slice(&delta.to_le_bytes());
            }
            Self::AdvanceTurn {
                active_seat,
                turn_number,
            } => {
                out.push(9);
                out.extend_from_slice(&(*active_seat as u64).to_le_bytes());
                out.extend_from_slice(&turn_number.to_le_bytes());
            }
        }
    }
}

/// Complete redacted sync transmission pairing a [`SessionSyncEnvelope`] with its payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPacket {
    /// Sequence, checksum, and redaction metadata envelope.
    pub envelope: SessionSyncEnvelope,
    /// Per-seat redacted zone projections (populated for checkpoints, reconnects, recovery, and spectators).
    pub views: Vec<RedactedSeatState>,
    /// Viewer-safe delta operations included with this packet.
    pub delta_ops: Vec<RedactedDeltaOp>,
    /// Base checkpoint sequence referenced during reconnect catch-up or desync recovery.
    pub checkpoint_seq: Option<u64>,
    /// Simulation tick represented by this packet.
    pub frame_tick: u64,
}

impl SyncPacket {
    /// Returns `true` if `card_name` appears in any view or delta op in this packet.
    #[must_use]
    pub fn exposes_card_name(&self, card_name: &str) -> bool {
        let in_views = self.views.iter().any(|v| v.exposes_card_name(card_name));
        let in_deltas = self.delta_ops.iter().any(|op| match op {
            RedactedDeltaOp::DrawCard { card, .. }
            | RedactedDeltaOp::ExileFaceDown { card, .. } => card.as_deref() == Some(card_name),
            RedactedDeltaOp::CastSpell { card, .. }
            | RedactedDeltaOp::CastCommander { card, .. }
            | RedactedDeltaOp::ResolvePermanent { card, .. }
            | RedactedDeltaOp::DestroyToGraveyard { card, .. }
            | RedactedDeltaOp::ExileFaceUp { card, .. } => card == card_name,
            RedactedDeltaOp::AdjustLife { .. } | RedactedDeltaOp::AdvanceTurn { .. } => false,
        });
        in_views || in_deltas
    }
}

/// Projects authoritative seat snapshots into viewer-safe redacted views.
///
/// - `viewer == Some(seat)` reveals `own_hand` strictly for `seat`.
/// - `viewer == None` redacts every seat's hand for public spectators.
/// - `library` and `exile_face_down` are never exposed to any viewer.
#[must_use]
pub fn redact_seats_for_viewer(
    authoritative: &[SeatZoneState],
    viewer: Option<usize>,
) -> Vec<RedactedSeatState> {
    authoritative
        .iter()
        .map(|seat| {
            let is_self = viewer == Some(seat.seat_index);
            RedactedSeatState {
                seat_index: seat.seat_index,
                display_name: seat.display_name.clone(),
                is_self,
                life: seat.life,
                commander_tax: seat.commander_tax,
                battlefield: seat.battlefield.clone(),
                graveyard: seat.graveyard.clone(),
                exile_face_up: seat.exile_face_up.clone(),
                command_zone: seat.command_zone.clone(),
                stack: seat.stack.clone(),
                hand_count: seat.hand.len(),
                library_count: seat.library.len(),
                exile_face_down_count: seat.exile_face_down.len(),
                own_hand: is_self.then(|| seat.hand.clone()),
            }
        })
        .collect()
}

/// Verifies that `views` contain zero unauthorized hidden-zone leaks for `recipient_seat`.
///
/// When `allow_delayed_hands` is `true`, non-owner `own_hand` entries are permitted solely
/// for delay-cleared caster hand-reveal broadcasts; libraries and face-down exiles remain
/// strictly forbidden in all modes.
pub fn verify_redaction(
    authoritative: &[SeatZoneState],
    recipient_seat: Option<usize>,
    views: &[RedactedSeatState],
    allow_delayed_hands: bool,
) -> Result<(), SyncError> {
    for view in views {
        let Some(owner) = authoritative
            .iter()
            .find(|seat| seat.seat_index == view.seat_index)
        else {
            return Err(SyncError::UnknownSeat {
                seat: view.seat_index,
                seat_count: authoritative.len(),
            });
        };

        let viewer_owns_seat = recipient_seat == Some(view.seat_index);
        if let Some(hand) = &view.own_hand {
            if !viewer_owns_seat && !allow_delayed_hands {
                let leaked_card = hand
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "<empty_hand_revealed>".to_owned());
                return Err(SyncError::UnredactedHiddenZone {
                    recipient_seat,
                    leaked_owner_seat: owner.seat_index,
                    zone: "hand".to_owned(),
                    card_name: leaked_card,
                });
            }
            // Reject foreign cards smuggled into an owner's own_hand view.
            for card in hand {
                if !owner.hand.iter().any(|c| c == card) {
                    return Err(SyncError::UnredactedHiddenZone {
                        recipient_seat,
                        leaked_owner_seat: find_secret_owner(authoritative, card)
                            .unwrap_or(owner.seat_index),
                        zone: "hand".to_owned(),
                        card_name: card.clone(),
                    });
                }
            }
        }

        // Verify no seat's private library or face-down exile card leaked into public zones.
        for secret_owner in authoritative {
            for lib_card in &secret_owner.library {
                let allowed_elsewhere = is_card_public(secret_owner, lib_card)
                    || (viewer_owns_seat && owner.hand.iter().any(|c| c == lib_card));
                if !allowed_elsewhere && view.exposes_in_public_zones(lib_card) {
                    return Err(SyncError::UnredactedHiddenZone {
                        recipient_seat,
                        leaked_owner_seat: secret_owner.seat_index,
                        zone: "library".to_owned(),
                        card_name: lib_card.clone(),
                    });
                }
            }
            for fd_card in &secret_owner.exile_face_down {
                let allowed_elsewhere = is_card_public(secret_owner, fd_card)
                    || (viewer_owns_seat && owner.hand.iter().any(|c| c == fd_card));
                if !allowed_elsewhere && view.exposes_in_public_zones(fd_card) {
                    return Err(SyncError::UnredactedHiddenZone {
                        recipient_seat,
                        leaked_owner_seat: secret_owner.seat_index,
                        zone: "exile_face_down".to_owned(),
                        card_name: fd_card.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Verifies that delta operations never expose secret cards to unauthorized viewers.
pub fn verify_delta_redaction(
    recipient_seat: Option<usize>,
    delta_ops: &[RedactedDeltaOp],
) -> Result<(), SyncError> {
    for op in delta_ops {
        match op {
            RedactedDeltaOp::DrawCard {
                seat,
                card: Some(card),
            } if recipient_seat != Some(*seat) => {
                return Err(SyncError::UnredactedHiddenZone {
                    recipient_seat,
                    leaked_owner_seat: *seat,
                    zone: "draw_delta".to_owned(),
                    card_name: card.clone(),
                });
            }
            RedactedDeltaOp::ExileFaceDown {
                seat,
                card: Some(card),
            } => {
                return Err(SyncError::UnredactedHiddenZone {
                    recipient_seat,
                    leaked_owner_seat: *seat,
                    zone: "exile_face_down_delta".to_owned(),
                    card_name: card.clone(),
                });
            }
            _ => {}
        }
    }
    Ok(())
}

/// Computes the deterministic FNV-1a checksum of the full authoritative server state.
#[must_use]
pub fn compute_authoritative_checksum(
    seats: &[SeatZoneState],
    active_seat: usize,
    turn_number: u32,
    room_phase: RoomPhase,
    betrayal_mode: BetrayalModeFlag,
) -> u64 {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"ef-sync-state-v1");
    buf.extend_from_slice(&(active_seat as u64).to_le_bytes());
    buf.extend_from_slice(&turn_number.to_le_bytes());
    buf.push(room_phase_tag(room_phase));
    buf.push(match betrayal_mode {
        BetrayalModeFlag::PureCoOp => 0,
        BetrayalModeFlag::PvPvEEnabled => 1,
    });
    buf.extend_from_slice(&(seats.len() as u64).to_le_bytes());
    for seat in seats {
        seat.write_canonical_bytes(&mut buf);
    }
    fnv1a_64(&buf)
}

/// Computes the deterministic FNV-1a digest of a redacted payload (`views` + `delta_ops`).
#[must_use]
pub fn compute_payload_digest(views: &[RedactedSeatState], delta_ops: &[RedactedDeltaOp]) -> u64 {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"ef-sync-payload-v1");
    buf.extend_from_slice(&(views.len() as u64).to_le_bytes());
    for view in views {
        view.write_canonical_bytes(&mut buf);
    }
    buf.extend_from_slice(&(delta_ops.len() as u64).to_le_bytes());
    for op in delta_ops {
        op.write_canonical_bytes(&mut buf);
    }
    fnv1a_64(&buf)
}

fn is_card_public(seat: &SeatZoneState, card_name: &str) -> bool {
    seat.battlefield.iter().any(|c| c == card_name)
        || seat.graveyard.iter().any(|c| c == card_name)
        || seat.exile_face_up.iter().any(|c| c == card_name)
        || seat.command_zone.iter().any(|c| c == card_name)
        || seat.stack.iter().any(|c| c == card_name)
}

fn find_secret_owner(authoritative: &[SeatZoneState], card_name: &str) -> Option<usize> {
    authoritative.iter().find_map(|seat| {
        (seat.hand.iter().any(|c| c == card_name)
            || seat.library.iter().any(|c| c == card_name)
            || seat.exile_face_down.iter().any(|c| c == card_name))
        .then_some(seat.seat_index)
    })
}

const fn room_phase_tag(phase: RoomPhase) -> u8 {
    match phase {
        RoomPhase::Open => 1,
        RoomPhase::Rule0Negotiation => 2,
        RoomPhase::ReadyCheck => 3,
        RoomPhase::InMatch => 4,
        RoomPhase::PostGame => 5,
    }
}

fn write_str(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
}

fn write_opt_str(out: &mut Vec<u8>, value: Option<&str>) {
    match value {
        Some(s) => {
            out.push(1);
            write_str(out, s);
        }
        None => out.push(0),
    }
}

fn write_str_slice(out: &mut Vec<u8>, values: &[String]) {
    out.extend_from_slice(&(values.len() as u64).to_le_bytes());
    for item in values {
        write_str(out, item);
    }
}
