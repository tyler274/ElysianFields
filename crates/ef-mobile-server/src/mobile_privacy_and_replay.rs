//! Mobile server session-token constant-time verification, 64-slot sliding
//! anti-replay sequence window, and privacy-safe push/session snapshot redaction.
//!
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Width of the sliding per-seat anti-replay sequence window.
pub const MOBILE_REPLAY_WINDOW_SIZE: u64 = 64;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const MOBILE_SECURITY_KANI_HARNESS_COUNT: usize = 2;

/// Length-safe, zero-early-exit constant-time byte-slice comparison.
#[must_use]
pub fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    let max_len = if a.len() > b.len() { a.len() } else { b.len() };
    let mut idx = 0usize;
    while idx < max_len {
        let ab = if idx < a.len() { a[idx] } else { 0 };
        let bb = if idx < b.len() { b[idx] } else { 0 };
        diff |= usize::from(ab ^ bb);
        idx += 1;
    }
    diff == 0
}

/// Decision produced when validating an incoming per-seat sequence number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileReplayDecision {
    /// Sequence accepted and window advanced.
    Accepted,
    /// Rejected because sequence number `0` is reserved/invalid.
    RejectedZero,
    /// Rejected because sequence number was already observed within the window.
    RejectedDuplicate,
    /// Rejected because sequence number fell behind the 64-slot window floor.
    RejectedStale,
    /// Rejected because sequence number jumped more than `64` ahead of `highest`.
    RejectedForwardJump,
}

impl MobileReplayDecision {
    /// Returns `true` only when the sequence number was accepted.
    #[must_use]
    pub const fn is_accepted(self) -> bool {
        matches!(self, Self::Accepted)
    }
}

/// Deterministic 64-slot sliding anti-replay window for a single mobile seat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileReplayWindow {
    /// Highest accepted sequence number (`0` before any accepted packet).
    pub highest_seq: u64,
    /// Bitmask of seen packets relative to `highest_seq` (`bit 0` = `highest_seq`).
    pub seen_bitmap: u64,
}

impl MobileReplayWindow {
    /// Creates an empty replay window expecting sequence numbers `>= 1`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            highest_seq: 0,
            seen_bitmap: 0,
        }
    }

    /// Evaluates `incoming_seq` against the window and mutates state only on accept.
    pub fn check_and_record(&mut self, incoming_seq: u64) -> MobileReplayDecision {
        let (next, decision) = evaluate_mobile_replay_pure(*self, incoming_seq);
        if decision.is_accepted() {
            *self = next;
        }
        decision
    }
}

/// Pure transition function for the 64-slot mobile anti-replay sequence window.
#[must_use]
pub const fn evaluate_mobile_replay_pure(
    window: MobileReplayWindow,
    incoming_seq: u64,
) -> (MobileReplayWindow, MobileReplayDecision) {
    if incoming_seq == 0 {
        return (window, MobileReplayDecision::RejectedZero);
    }

    if window.highest_seq == 0 {
        if incoming_seq > MOBILE_REPLAY_WINDOW_SIZE {
            return (window, MobileReplayDecision::RejectedForwardJump);
        }
        let next = MobileReplayWindow {
            highest_seq: incoming_seq,
            seen_bitmap: 1u64,
        };
        return (next, MobileReplayDecision::Accepted);
    }

    if incoming_seq > window.highest_seq {
        let delta = incoming_seq - window.highest_seq;
        if delta > MOBILE_REPLAY_WINDOW_SIZE {
            return (window, MobileReplayDecision::RejectedForwardJump);
        }
        let shifted = if delta == MOBILE_REPLAY_WINDOW_SIZE {
            0u64
        } else {
            window.seen_bitmap << delta
        };
        let next = MobileReplayWindow {
            highest_seq: incoming_seq,
            seen_bitmap: shifted | 1u64,
        };
        (next, MobileReplayDecision::Accepted)
    } else {
        let age = window.highest_seq - incoming_seq;
        if age >= MOBILE_REPLAY_WINDOW_SIZE {
            return (window, MobileReplayDecision::RejectedStale);
        }
        let bit = 1u64 << age;
        if (window.seen_bitmap & bit) != 0 {
            return (window, MobileReplayDecision::RejectedDuplicate);
        }
        let next = MobileReplayWindow {
            highest_seq: window.highest_seq,
            seen_bitmap: window.seen_bitmap | bit,
        };
        (next, MobileReplayDecision::Accepted)
    }
}

/// Visibility mode controlling mobile push/session snapshot redaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileSessionVisibility {
    /// Hide private hand, decklist, and commanders from non-owners/non-hosts.
    Closed,
    /// Hide private hand and decklist from non-owners/non-hosts, revealing commanders.
    CommandersOnly,
    /// Reveal decklist and commanders publicly; private hand still restricted to owner.
    Open,
}

/// Viewer identity requesting a mobile push/session snapshot projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileViewerRole {
    /// Authoritative host validator able to inspect decklists for rule checks.
    HostValidator,
    /// Seated player identified by seat index.
    Seat(u8),
    /// Unseated spectator / push preview receiver.
    Spectator,
}

/// Pure policy check deciding whether a viewer may see private hand cards.
#[must_use]
pub const fn can_view_private_hand(owner_seat: u8, viewer: MobileViewerRole) -> bool {
    matches!(viewer, MobileViewerRole::Seat(seat) if seat == owner_seat)
}

/// Pure policy check deciding whether a viewer may see decklist entries.
#[must_use]
pub const fn can_view_decklist(
    visibility: MobileSessionVisibility,
    owner_seat: u8,
    viewer: MobileViewerRole,
) -> bool {
    match viewer {
        MobileViewerRole::HostValidator => true,
        MobileViewerRole::Seat(seat) if seat == owner_seat => true,
        MobileViewerRole::Seat(_) | MobileViewerRole::Spectator => {
            matches!(visibility, MobileSessionVisibility::Open)
        }
    }
}

/// Pure policy check deciding whether a viewer may see commander names.
#[must_use]
pub const fn can_view_commanders(
    visibility: MobileSessionVisibility,
    owner_seat: u8,
    viewer: MobileViewerRole,
) -> bool {
    match viewer {
        MobileViewerRole::HostValidator => true,
        MobileViewerRole::Seat(seat) if seat == owner_seat => true,
        MobileViewerRole::Seat(_) | MobileViewerRole::Spectator => matches!(
            visibility,
            MobileSessionVisibility::CommandersOnly | MobileSessionVisibility::Open
        ),
    }
}

/// Unredacted mobile session snapshot for a single seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileSessionSnapshot {
    /// Session identifier string.
    pub session_id: String,
    /// Seat owning this private snapshot.
    pub owner_seat: u8,
    /// Active visibility mode for the session.
    pub visibility: MobileSessionVisibility,
    /// Private hand card labels (always redacted for non-owners).
    pub private_hand: Vec<String>,
    /// Private decklist card labels (redacted when `Closed` or `CommandersOnly`).
    pub decklist_cards: Vec<String>,
    /// Commander labels (redacted when `Closed` for non-owners/non-hosts).
    pub commanders: Vec<String>,
}

/// Redacted mobile push/session snapshot safe for delivery to the viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedMobileSnapshot {
    /// Session identifier string.
    pub session_id: String,
    /// Seat owning the projected snapshot.
    pub owner_seat: u8,
    /// Visibility mode enforced.
    pub visibility: MobileSessionVisibility,
    /// Visible hand cards (`empty` for non-owners).
    pub private_hand: Vec<String>,
    /// Total hidden hand count (safe summary metadata).
    pub hand_count: usize,
    /// Visible decklist cards (`empty` when redacted).
    pub decklist_cards: Vec<String>,
    /// Total decklist count (safe summary metadata).
    pub decklist_count: usize,
    /// Visible commander labels (`empty` when redacted under `Closed`).
    pub commanders: Vec<String>,
    /// Deterministic hex digest sealing the redacted projection via `ef_core::digest::fnv1a_64`.
    pub projection_digest: String,
}

/// Errors raised during mobile session authentication/projection checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MobileSecurityError {
    /// Presented session token did not match expected secret token.
    #[error("mobile session token mismatch")]
    InvalidSessionToken,
}

/// Verifies a mobile session token using [`ct_eq_bytes`].
pub fn verify_mobile_session_token(
    expected_token: &[u8],
    presented_token: &[u8],
) -> Result<(), MobileSecurityError> {
    if expected_token.is_empty() || !ct_eq_bytes(expected_token, presented_token) {
        return Err(MobileSecurityError::InvalidSessionToken);
    }
    Ok(())
}

/// Projects a [`MobileSessionSnapshot`] strictly redacting hidden fields per
/// `visibility` and `viewer` role, sealed with `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn project_mobile_snapshot(
    snapshot: &MobileSessionSnapshot,
    viewer: MobileViewerRole,
) -> RedactedMobileSnapshot {
    let private_hand = if can_view_private_hand(snapshot.owner_seat, viewer) {
        snapshot.private_hand.clone()
    } else {
        Vec::new()
    };
    let decklist_cards = if can_view_decklist(snapshot.visibility, snapshot.owner_seat, viewer) {
        snapshot.decklist_cards.clone()
    } else {
        Vec::new()
    };
    let commanders = if can_view_commanders(snapshot.visibility, snapshot.owner_seat, viewer) {
        snapshot.commanders.clone()
    } else {
        Vec::new()
    };

    let digest_payload = serde_json::to_vec(&(
        &snapshot.session_id,
        snapshot.owner_seat,
        snapshot.visibility,
        &private_hand,
        snapshot.private_hand.len(),
        &decklist_cards,
        snapshot.decklist_cards.len(),
        &commanders,
    ))
    .unwrap_or_default();
    let projection_digest = format!("{:016x}", fnv1a_64(&digest_payload));

    RedactedMobileSnapshot {
        session_id: snapshot.session_id.clone(),
        owner_seat: snapshot.owner_seat,
        visibility: snapshot.visibility,
        hand_count: snapshot.private_hand.len(),
        private_hand,
        decklist_count: snapshot.decklist_cards.len(),
        decklist_cards,
        commanders,
        projection_digest,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// the 64-slot replay window rejects `0`, duplicates, stale packets, and
    /// forward jumps exceeding `64`.
    #[kani::proof]
    fn proof_mobile_replay_window_rejects_zero_dup_stale_and_jump() {
        let highest_seq: u64 = kani::any();
        let seen_bitmap: u64 = kani::any();
        let incoming_seq: u64 = kani::any();
        let window = MobileReplayWindow {
            highest_seq,
            seen_bitmap,
        };
        let (next, decision) = evaluate_mobile_replay_pure(window, incoming_seq);

        if incoming_seq == 0 {
            assert!(decision == MobileReplayDecision::RejectedZero);
            assert!(next == window);
        } else if highest_seq > 0 && incoming_seq > highest_seq {
            let delta = incoming_seq - highest_seq;
            if delta > MOBILE_REPLAY_WINDOW_SIZE {
                assert!(decision == MobileReplayDecision::RejectedForwardJump);
                assert!(next == window);
            } else {
                assert!(decision == MobileReplayDecision::Accepted);
                assert!(next.highest_seq == incoming_seq);
            }
        } else if highest_seq > 0 && highest_seq - incoming_seq >= MOBILE_REPLAY_WINDOW_SIZE {
            assert!(decision == MobileReplayDecision::RejectedStale);
            assert!(next == window);
        } else if highest_seq > 0 {
            let age = highest_seq - incoming_seq;
            let bit = 1u64 << age;
            if (seen_bitmap & bit) != 0 {
                assert!(decision == MobileReplayDecision::RejectedDuplicate);
                assert!(next == window);
            } else {
                assert!(decision == MobileReplayDecision::Accepted);
                assert!((next.seen_bitmap & bit) != 0);
            }
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// under `Closed` visibility, non-owner/non-host viewers can never inspect
    /// private hand, decklist, or commanders.
    #[kani::proof]
    fn proof_mobile_closed_visibility_redacts_non_owner_non_host() {
        let owner_seat: u8 = kani::any();
        let viewer_seat: u8 = kani::any();
        let is_spectator: bool = kani::any();
        let viewer = if is_spectator {
            MobileViewerRole::Spectator
        } else {
            MobileViewerRole::Seat(viewer_seat)
        };
        let is_owner = matches!(viewer, MobileViewerRole::Seat(s) if s == owner_seat);
        if !is_owner {
            assert!(!can_view_private_hand(owner_seat, viewer));
            assert!(!can_view_decklist(
                MobileSessionVisibility::Closed,
                owner_seat,
                viewer
            ));
            assert!(!can_view_commanders(
                MobileSessionVisibility::Closed,
                owner_seat,
                viewer
            ));
        }
    }
}
