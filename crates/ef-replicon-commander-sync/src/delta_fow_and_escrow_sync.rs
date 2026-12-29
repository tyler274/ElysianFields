//! 4-seat Commander Replicon delta-compression, reconnect fog-of-war
//! replication guard, monotonic tick rejection, and Ante escrow safety
//! invariants.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! pure-integer (zero floating-point math), and strictly ASCII.

use ef_mtg_politics::compute_ledger_digest_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of seats in a standard Commander pod.
pub const REPLICON_POD_SEATS: usize = 4;

/// Strictly monotonic delta-tick guard: returns `true` only when
/// `incoming_tick > last_seen_tick`.
#[must_use]
pub const fn accept_monotonic_delta_tick(last_seen_tick: u64, incoming_tick: u64) -> bool {
    incoming_tick > last_seen_tick
}

/// Authoritative predicate controlling whether `private_decklist` entries may
/// be included in a replicated snapshot sent to `recipient_seat`.
#[must_use]
pub const fn should_replicate_private_decklist(
    owner_seat: u8,
    recipient_seat: Option<u8>,
    decklists_visible: bool,
) -> bool {
    if decklists_visible {
        return true;
    }
    match recipient_seat {
        Some(recipient) => recipient == owner_seat,
        None => false,
    }
}

/// Authoritative predicate controlling whether live hidden zones (`hand`,
/// `library_order`, `face_down`) may be replicated to `recipient_seat`.
#[must_use]
pub const fn should_replicate_hidden_zone(owner_seat: u8, recipient_seat: Option<u8>) -> bool {
    match recipient_seat {
        Some(recipient) => recipient == owner_seat,
        None => false,
    }
}

/// Errors emitted by [`DeltaSyncGuard`] or escrow invariant checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DeltaSyncError {
    /// Incoming delta tick is stale or replayed (`<= last_seen_tick`).
    #[error("rejected stale or replayed delta tick {incoming_tick} (last seen {last_seen_tick})")]
    StaleOrReplayedTick {
        last_seen_tick: u64,
        incoming_tick: u64,
    },

    /// Seat index exceeded `0..4`.
    #[error("seat index {seat} out of range for 4-player pod")]
    SeatOutOfRange { seat: u8 },

    /// Attempted to replicate an escrow state that places starters or learned
    /// gem designs at risk.
    #[error(
        "escrow replication invariant violated: starters_at_risk={starters_at_risk}, designs_at_risk={designs_at_risk}"
    )]
    ProtectedEscrowViolation {
        starters_at_risk: u32,
        designs_at_risk: u32,
    },
}

/// Per-seat authoritative state prior to Replicon delta redaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthoritativeSeatDelta {
    pub owner_seat: u8,
    pub public_cards: Vec<String>,
    pub hand_cards: Vec<String>,
    pub library_order: Vec<String>,
    pub face_down_cards: Vec<String>,
    pub private_decklist: Vec<String>,
    pub escrow: EscrowReplicationStatus,
}

/// Replicated Ante escrow safety status confirming zero loss exposure for
/// starter decks and permanent learned gem designs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EscrowReplicationStatus {
    pub starter_decks_protected: u32,
    pub learned_designs_protected: u32,
    pub pending_satchel_units: u32,
    pub starters_at_risk: u32,
    pub designs_at_risk: u32,
}

impl EscrowReplicationStatus {
    /// Validates that zero starter decks and zero learned gem designs are risked.
    pub const fn verify_safe(self) -> Result<(), DeltaSyncError> {
        if self.starters_at_risk != 0 || self.designs_at_risk != 0 {
            Err(DeltaSyncError::ProtectedEscrowViolation {
                starters_at_risk: self.starters_at_risk,
                designs_at_risk: self.designs_at_risk,
            })
        } else {
            Ok(())
        }
    }
}

/// Redaction-safe delta snapshot safe to serialize onto the wire for a single
/// recipient seat (or spectator when `recipient_seat == None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicatedSeatDelta {
    pub owner_seat: u8,
    pub recipient_seat: Option<u8>,
    pub decklists_visible: bool,
    pub public_cards: Vec<String>,
    pub hand_count: usize,
    pub library_count: usize,
    pub face_down_count: usize,
    pub decklist_count: usize,
    pub hand_cards: Vec<String>,
    pub library_order: Vec<String>,
    pub face_down_cards: Vec<String>,
    pub private_decklist: Vec<String>,
    pub hidden_zones_redacted: bool,
    pub private_decklist_redacted: bool,
    pub escrow: EscrowReplicationStatus,
}

impl ReplicatedSeatDelta {
    /// Returns `true` if any secret canary appears inside any replicated hidden
    /// zone or private decklist field.
    #[must_use]
    pub fn leaks_any_canary(&self, canaries: &[&str]) -> bool {
        for vec in [
            &self.hand_cards,
            &self.library_order,
            &self.face_down_cards,
            &self.private_decklist,
        ] {
            for item in vec {
                for canary in canaries {
                    if !canary.is_empty() && item.contains(canary) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Projects `auth` into a zero-leak [`ReplicatedSeatDelta`] for `recipient_seat`.
pub fn project_seat_delta_for_recipient(
    auth: &AuthoritativeSeatDelta,
    recipient_seat: Option<u8>,
    decklists_visible: bool,
) -> Result<ReplicatedSeatDelta, DeltaSyncError> {
    auth.escrow.verify_safe()?;
    let expose_hidden = should_replicate_hidden_zone(auth.owner_seat, recipient_seat);
    let expose_decklist =
        should_replicate_private_decklist(auth.owner_seat, recipient_seat, decklists_visible);

    Ok(ReplicatedSeatDelta {
        owner_seat: auth.owner_seat,
        recipient_seat,
        decklists_visible,
        public_cards: auth.public_cards.clone(),
        hand_count: auth.hand_cards.len(),
        library_count: auth.library_order.len(),
        face_down_count: auth.face_down_cards.len(),
        decklist_count: auth.private_decklist.len(),
        hand_cards: if expose_hidden {
            auth.hand_cards.clone()
        } else {
            Vec::new()
        },
        library_order: if expose_hidden {
            auth.library_order.clone()
        } else {
            Vec::new()
        },
        face_down_cards: if expose_hidden {
            auth.face_down_cards.clone()
        } else {
            Vec::new()
        },
        private_decklist: if expose_decklist {
            auth.private_decklist.clone()
        } else {
            Vec::new()
        },
        hidden_zones_redacted: !expose_hidden,
        private_decklist_redacted: !expose_decklist,
        escrow: auth.escrow,
    })
}

/// Monotonic 4-seat delta packet tracking ticks and sealing deterministic digests.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeltaSyncGuard {
    last_seen_ticks: [u64; REPLICON_POD_SEATS],
}

impl DeltaSyncGuard {
    /// Creates a fresh guard initialized at tick `0` for all 4 seats.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            last_seen_ticks: [0; REPLICON_POD_SEATS],
        }
    }

    /// Validates and advances the monotonic tick cursor for `seat`.
    pub fn accept_tick(&mut self, seat: u8, incoming_tick: u64) -> Result<(), DeltaSyncError> {
        let idx = usize::from(seat);
        if idx >= REPLICON_POD_SEATS {
            return Err(DeltaSyncError::SeatOutOfRange { seat });
        }
        let last = self.last_seen_ticks[idx];
        if !accept_monotonic_delta_tick(last, incoming_tick) {
            return Err(DeltaSyncError::StaleOrReplayedTick {
                last_seen_tick: last,
                incoming_tick,
            });
        }
        self.last_seen_ticks[idx] = incoming_tick;
        Ok(())
    }

    /// Returns the last accepted tick for `seat`, if in range.
    #[must_use]
    pub fn last_seen_tick(&self, seat: u8) -> Option<u64> {
        self.last_seen_ticks.get(usize::from(seat)).copied()
    }
}

/// Sealed 4-seat Replicon delta-sync bundle safe to deliver to `recipient_seat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicatedPodDeltaBundle {
    pub tick: u64,
    pub recipient_seat: Option<u8>,
    pub decklists_visible: bool,
    pub seats: [ReplicatedSeatDelta; REPLICON_POD_SEATS],
    pub digest_fnv1a64: u64,
}

/// Validates tick freshness, verifies escrow safety invariants across all 4
/// seats, redacts hidden zones and private decklists for `recipient_seat`, and
/// seals the bundle with `ef_mtg_politics::compute_ledger_digest_64`.
pub fn build_replicated_pod_delta_bundle(
    guard: &mut DeltaSyncGuard,
    recipient_seat: Option<u8>,
    tick: u64,
    decklists_visible: bool,
    auth_seats: &[AuthoritativeSeatDelta; REPLICON_POD_SEATS],
) -> Result<ReplicatedPodDeltaBundle, DeltaSyncError> {
    if let Some(seat) = recipient_seat {
        let idx = usize::from(seat);
        if idx >= REPLICON_POD_SEATS {
            return Err(DeltaSyncError::SeatOutOfRange { seat });
        }
        let last = guard.last_seen_ticks[idx];
        if !accept_monotonic_delta_tick(last, tick) {
            return Err(DeltaSyncError::StaleOrReplayedTick {
                last_seen_tick: last,
                incoming_tick: tick,
            });
        }
    }
    let seats = [
        project_seat_delta_for_recipient(&auth_seats[0], recipient_seat, decklists_visible)?,
        project_seat_delta_for_recipient(&auth_seats[1], recipient_seat, decklists_visible)?,
        project_seat_delta_for_recipient(&auth_seats[2], recipient_seat, decklists_visible)?,
        project_seat_delta_for_recipient(&auth_seats[3], recipient_seat, decklists_visible)?,
    ];
    if let Some(seat) = recipient_seat {
        guard.accept_tick(seat, tick)?;
    }
    let mut bundle = ReplicatedPodDeltaBundle {
        tick,
        recipient_seat,
        decklists_visible,
        seats,
        digest_fnv1a64: 0,
    };
    bundle.digest_fnv1a64 = serde_json::to_vec(&bundle)
        .map(|bytes| compute_ledger_digest_64(&bytes))
        .unwrap_or(0);
    Ok(bundle)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): stale or replayed delta ticks (`incoming <= last_seen`)
    /// are strictly rejected.
    #[kani::proof]
    fn kani_stale_or_replayed_delta_tick_rejected() {
        let last_seen: u64 = kani::any();
        let incoming: u64 = kani::any();
        let accepted = accept_monotonic_delta_tick(last_seen, incoming);

        if incoming <= last_seen {
            assert!(!accepted);
        } else {
            assert!(accepted);
        }
    }

    /// Harness 2 (zero-escape): non-owner and spectator snapshots strictly omit
    /// `private_decklist` when `decklists_visible == false` and ALWAYS omit live
    /// hidden zones (`hand`, `library_order`, `face_down`).
    #[kani::proof]
    fn kani_non_owner_snapshot_omits_private_decklist_when_hidden() {
        let owner: u8 = kani::any();
        let has_recipient: bool = kani::any();
        let recipient_id: u8 = kani::any();
        let decklists_visible: bool = kani::any();

        let recipient = if has_recipient {
            Some(recipient_id)
        } else {
            None
        };
        let is_owner = recipient == Some(owner);

        let decklist_exposed =
            should_replicate_private_decklist(owner, recipient, decklists_visible);
        let hidden_exposed = should_replicate_hidden_zone(owner, recipient);

        if !is_owner {
            assert!(!hidden_exposed);
            if !decklists_visible {
                assert!(!decklist_exposed);
            }
        }
    }
}
