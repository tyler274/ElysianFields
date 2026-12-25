//! Disconnect/reconnect ticket validation and redacted snapshot catch-up packets.

use std::collections::BTreeMap;

use ef_match_controller::fnv1a_64;
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::redaction::{RedactedZoneView, SeatZoneSnapshot, redact_for_viewer};
use crate::room::{CommanderRoom, LoggedRoomEvent, RoomPhase, SeatMember};

/// Client credential presented when resuming a dropped Commander lobby or match seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectTicket {
    /// Target room identifier.
    pub room_id: String,
    /// Seated player attempting to reconnect.
    pub player_id: PlayerId,
    /// Last monotonic event sequence number successfully applied by the client.
    pub last_seen_seq: u64,
    /// Deterministic resume token verified against the room's [`ResumeTokenStore`].
    pub resume_token: String,
}

/// Authoritative catch-up payload returned after verifying a [`ReconnectTicket`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatchUpPacket {
    /// Current room lifecycle phase.
    pub room_phase: RoomPhase,
    /// Current seat roster and connectivity flags.
    pub seats: Vec<SeatMember>,
    /// Seat-redacted zone snapshot scoped strictly to the reconnecting player.
    pub redacted_view: Vec<RedactedZoneView>,
    /// Latest room event sequence number at packet generation time.
    pub current_seq: u64,
    /// Ordered delta of events strictly after `ticket.last_seen_seq`.
    pub missed_events: Vec<LoggedRoomEvent>,
}

/// Typed rejection returned when a reconnect request fails verification.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReconnectError {
    /// Ticket targeted a different room identifier.
    #[error("ticket room mismatch: expected {expected}, got {actual}")]
    RoomMismatch {
        /// Authoritative room identifier.
        expected: String,
        /// Room identifier presented inside the ticket.
        actual: String,
    },
    /// Player ID inside the ticket is not seated in the room.
    #[error("player {0} is not seated in this room")]
    PlayerNotSeated(PlayerId),
    /// Resume token is missing or failed validation.
    #[error("invalid reconnect resume token")]
    InvalidToken,
    /// Client claimed a sequence number newer than the room's current log head.
    #[error("ticket last_seen_seq {last_seen_seq} exceeds current_seq {current_seq}")]
    SequenceAhead {
        /// Client-reported sequence number.
        last_seen_seq: u64,
        /// Authoritative room log head.
        current_seq: u64,
    },
}

/// Deterministic FNV-1a resume token registry keyed by seated [`PlayerId`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeTokenStore {
    /// Authoritative room identifier bound to issued tokens.
    room_id: String,
    /// Issued hex resume tokens per seated player.
    tokens: BTreeMap<PlayerId, String>,
}

impl ResumeTokenStore {
    /// Creates an empty token store bound to `room_id`.
    #[must_use]
    pub fn new(room_id: impl Into<String>) -> Self {
        Self {
            room_id: room_id.into(),
            tokens: BTreeMap::new(),
        }
    }

    /// Issues and stores a deterministic [`ReconnectTicket`] for a seated player.
    pub fn issue_ticket(
        &mut self,
        room: &CommanderRoom,
        player_id: PlayerId,
        salt: u64,
    ) -> Result<ReconnectTicket, ReconnectError> {
        if room.room_id != self.room_id {
            return Err(ReconnectError::RoomMismatch {
                expected: self.room_id.clone(),
                actual: room.room_id.clone(),
            });
        }
        if room.seat(player_id).is_none() {
            return Err(ReconnectError::PlayerNotSeated(player_id));
        }
        let resume_token = derive_resume_token(&room.room_id, player_id, salt);
        let _ = self.tokens.insert(player_id, resume_token.clone());
        Ok(ReconnectTicket {
            room_id: room.room_id.clone(),
            player_id,
            last_seen_seq: room.current_seq(),
            resume_token,
        })
    }

    /// Verifies that `ticket` matches the stored token for its room and player.
    pub fn verify_ticket(&self, ticket: &ReconnectTicket) -> Result<(), ReconnectError> {
        if ticket.room_id != self.room_id {
            return Err(ReconnectError::RoomMismatch {
                expected: self.room_id.clone(),
                actual: ticket.room_id.clone(),
            });
        }
        let Some(expected) = self.tokens.get(&ticket.player_id) else {
            return Err(ReconnectError::InvalidToken);
        };
        if !constant_time_eq(expected.as_bytes(), ticket.resume_token.as_bytes()) {
            return Err(ReconnectError::InvalidToken);
        }
        Ok(())
    }

    /// Revokes any stored resume token for `player_id`.
    pub fn revoke(&mut self, player_id: PlayerId) {
        let _ = self.tokens.remove(&player_id);
    }
}

/// Derives a deterministic 16-hex-character resume token from room, player, and salt.
#[must_use]
pub fn derive_resume_token(room_id: &str, player_id: PlayerId, salt: u64) -> String {
    let mut material = Vec::with_capacity(room_id.len() + 13);
    material.extend_from_slice(room_id.as_bytes());
    material.push(0x1f);
    material.extend_from_slice(&player_id.0.to_le_bytes());
    material.extend_from_slice(&salt.to_le_bytes());
    format!("{:016x}", fnv1a_64(&material))
}

/// Validates a reconnect ticket, marks the seat connected, and returns a redacted catch-up packet.
pub fn build_reconnect_catchup(
    room: &mut CommanderRoom,
    full_seats: &[SeatZoneSnapshot],
    ticket: &ReconnectTicket,
    token_store: &ResumeTokenStore,
) -> Result<CatchUpPacket, ReconnectError> {
    if ticket.room_id != room.room_id {
        return Err(ReconnectError::RoomMismatch {
            expected: room.room_id.clone(),
            actual: ticket.room_id.clone(),
        });
    }
    if room.seat(ticket.player_id).is_none() {
        return Err(ReconnectError::PlayerNotSeated(ticket.player_id));
    }
    token_store.verify_ticket(ticket)?;
    if ticket.last_seen_seq > room.current_seq() {
        return Err(ReconnectError::SequenceAhead {
            last_seen_seq: ticket.last_seen_seq,
            current_seq: room.current_seq(),
        });
    }

    // Reconnecting marks the seat connected and logs PlayerReconnected if it was offline.
    if room.reconnect(ticket.player_id).is_err() {
        return Err(ReconnectError::PlayerNotSeated(ticket.player_id));
    }

    let missed_events = room.events_since(ticket.last_seen_seq);
    let redacted_view = redact_for_viewer(full_seats, Some(ticket.player_id));

    Ok(CatchUpPacket {
        room_phase: room.phase,
        seats: room.seats.clone(),
        redacted_view,
        current_seq: room.current_seq(),
        missed_events,
    })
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
