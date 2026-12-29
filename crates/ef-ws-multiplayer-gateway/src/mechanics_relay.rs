//! WebSocket gateway relay projections for Commander mechanics (Monarch,
//! Initiative/Undercity, Goad, Read Ahead Sagas, Watchers, and Rollback depth)
//! strictly enforcing `DecklistVisibility` and hidden-zone isolation for seats
//! and spectators.

use std::collections::BTreeMap;

use ef_commander_tcp_net::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::privacy_and_replay_guard::{
    DecklistVisibility, GatewayDecklistFrame, RedactedGatewayDecklistFrame,
    redact_gateway_decklist_frame,
};

/// Wire-safe replicated mechanics snapshot relayed over RFC 6455 WebSocket frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayedMechanicsFrame {
    /// Monotonic relay sequence number.
    pub seq: u64,
    /// Current 1-based turn number.
    pub turn_number: u32,
    /// Current Monarch seat index, if any (CR 724).
    pub monarch_seat: Option<u8>,
    /// Current Initiative holder seat index, if any (CR 725).
    pub initiative_seat: Option<u8>,
    /// Undercity room label per seat index.
    pub initiative_rooms: BTreeMap<u8, String>,
    /// Number of currently goaded creatures.
    pub goaded_creatures_count: usize,
    /// Number of active tracked Sagas.
    pub active_sagas_count: usize,
    /// Spells cast this turn.
    pub spells_cast_this_turn: u32,
    /// Whether Morbid is active this turn.
    pub morbid_met: bool,
    /// Active rollback checkpoint depth.
    pub rollback_depth: usize,
    /// Deterministic FNV-1a 64-bit digest over this frame (computed via `ef_commander_tcp_net`).
    pub frame_digest: u64,
}

impl RelayedMechanicsFrame {
    /// Recomputes and stores `frame_digest` deterministically.
    pub fn seal_digest(&mut self) {
        self.frame_digest = 0;
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        self.frame_digest = fnv1a_64(&bytes);
    }

    /// Returns `true` when `frame_digest` matches the recomputed payload digest.
    #[must_use]
    pub fn has_valid_digest(&self) -> bool {
        let mut copy = self.clone();
        copy.seal_digest();
        self.frame_digest != 0 && self.frame_digest == copy.frame_digest
    }
}

/// Recipient-projected multiplayer pod frame combining mechanics and redacted decklists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayedPodProjection {
    /// Public mechanics summary with verified digest.
    pub mechanics: RelayedMechanicsFrame,
    /// Per-seat decklist frames strictly redacted for this recipient.
    pub decklists: Vec<RedactedGatewayDecklistFrame>,
    /// `true` when delivered to a non-seated spectator (`recipient_seat == None`).
    pub is_spectator: bool,
}

/// Projects a pod mechanics frame plus seat decklists strictly for a recipient or spectator.
///
/// Enforces `DecklistVisibility`: non-owner seats and spectators NEVER receive hidden
/// `decklist_cards` when visibility is `DecklistVisibility::Closed`, and NEVER receive
/// opponent `hand_cards` or `library_order` under any visibility mode.
#[must_use]
pub fn project_mechanics_for_recipient(
    mechanics: &RelayedMechanicsFrame,
    decklists: &[GatewayDecklistFrame],
    visibility: DecklistVisibility,
    recipient_seat: Option<u8>,
    is_host_validator: bool,
    reveal_commanders_only: bool,
) -> RelayedPodProjection {
    let mut sealed = mechanics.clone();
    sealed.seal_digest();
    let redacted = decklists
        .iter()
        .map(|frame| {
            redact_gateway_decklist_frame(
                frame,
                visibility,
                recipient_seat,
                is_host_validator,
                reveal_commanders_only,
            )
        })
        .collect();

    RelayedPodProjection {
        mechanics: sealed,
        decklists: redacted,
        is_spectator: recipient_seat.is_none(),
    }
}

/// Verifies exact reconnect parity and digest validity between two relayed mechanics frames.
#[must_use]
pub fn verify_reconnect_frame_parity(
    expected: &RelayedMechanicsFrame,
    received: &RelayedMechanicsFrame,
) -> bool {
    expected.has_valid_digest() && received.has_valid_digest() && expected == received
}
