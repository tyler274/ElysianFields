#![forbid(unsafe_code)]
//! Multi-pod state isolation, seat-scoped visibility redaction (reusing
//! `ef_commander_lobby::DecklistPrivacyMode`), 64-slot reconnect anti-replay
//! cursors, and unanimous 4-seat Ante consensus gating.
//!
//! Pure integer, zero-float, `wasm32`-clean. Reuses `crate::pod::fnv1a_64_bytes`.

use std::collections::BTreeSet;

use ef_commander_lobby::{DecklistPrivacyMode, decklist_projection_mask};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::pod::fnv1a_64_bytes;

/// Sliding window size for per-seat reconnect anti-replay sequence numbers.
pub const RECONNECT_REPLAY_WINDOW_SIZE: u64 = 64;

/// Fixed seat count for unanimous Ante opt-in consensus checks.
pub const POD_ANTE_SEAT_COUNT: usize = 4;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const POD_ISOLATION_KANI_HARNESS_COUNT: usize = 2;

/// Length-safe, zero-early-exit constant-time byte slice equality check.
#[must_use]
pub fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    let max_len = if a.len() >= b.len() { a.len() } else { b.len() };
    let mut i = 0;
    while i < max_len {
        let ba = if i < a.len() { a[i] } else { 0 };
        let bb = if i < b.len() { b[i] } else { 0 };
        diff |= usize::from(ba ^ bb);
        i += 1;
    }
    diff == 0
}

/// Typed isolation or authentication error emitted by pod isolation checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum PodIsolationError {
    /// A pod registry contained `pod_id == 0`.
    #[error("invalid pod_id 0 in pod registry")]
    InvalidZeroPodId,
    /// Two pods in the registry shared the same `pod_id`.
    #[error("duplicate pod_id {pod_id} in pod registry")]
    DuplicatePodId { pod_id: u64 },
    /// Two bindings within a single pod shared the same `seat_id`.
    #[error("duplicate seat_id {seat_id} in pod {pod_id}")]
    DuplicateSeatId { pod_id: u64, seat_id: u8 },
    /// Command or snapshot viewer targeted a different pod than allowed.
    #[error("cross-pod access rejected: expected pod {expected_pod_id}, got {got_pod_id}")]
    CrossPodRejected {
        expected_pod_id: u64,
        got_pod_id: u64,
    },
    /// Envelope referenced a seat with no active binding in this pod.
    #[error("unknown seat {seat_id} in pod {pod_id}")]
    UnknownSeat { pod_id: u64, seat_id: u8 },
    /// Envelope session token failed constant-time verification.
    #[error("invalid session token for seat {seat_id} in pod {pod_id}")]
    InvalidSessionToken { pod_id: u64, seat_id: u8 },
}

/// Authoritative binding associating a seat in one pod with its session token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodSeatBinding {
    pub pod_id: u64,
    pub seat_id: u8,
    pub expected_token: [u8; 32],
}

/// Incoming pod-scoped command envelope awaiting isolation and token validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodScopedEnvelope {
    pub pod_id: u64,
    pub seat_id: u8,
    pub session_token: [u8; 32],
    pub sequence: u64,
}

/// Verifies every registered pod ID is non-zero and pairwise distinct.
pub fn verify_unique_pod_registry(pod_ids: &[u64]) -> Result<(), PodIsolationError> {
    let mut seen = BTreeSet::new();
    for &pod_id in pod_ids {
        if pod_id == 0 {
            return Err(PodIsolationError::InvalidZeroPodId);
        }
        if !seen.insert(pod_id) {
            return Err(PodIsolationError::DuplicatePodId { pod_id });
        }
    }
    Ok(())
}

/// Validates that `envelope` targets `expected_pod_id`, all `seat_bindings`
/// belong to `expected_pod_id` with unique seat IDs, and the session token
/// matches in constant time.
pub fn validate_pod_command_scope(
    expected_pod_id: u64,
    seat_bindings: &[PodSeatBinding],
    envelope: &PodScopedEnvelope,
) -> Result<(), PodIsolationError> {
    if expected_pod_id == 0 {
        return Err(PodIsolationError::InvalidZeroPodId);
    }
    if envelope.pod_id != expected_pod_id {
        return Err(PodIsolationError::CrossPodRejected {
            expected_pod_id,
            got_pod_id: envelope.pod_id,
        });
    }

    let mut seen_seats = BTreeSet::new();
    let mut matched_binding: Option<&PodSeatBinding> = None;
    for binding in seat_bindings {
        if binding.pod_id != expected_pod_id {
            return Err(PodIsolationError::CrossPodRejected {
                expected_pod_id,
                got_pod_id: binding.pod_id,
            });
        }
        if !seen_seats.insert(binding.seat_id) {
            return Err(PodIsolationError::DuplicateSeatId {
                pod_id: expected_pod_id,
                seat_id: binding.seat_id,
            });
        }
        if binding.seat_id == envelope.seat_id {
            matched_binding = Some(binding);
        }
    }

    let binding = matched_binding.ok_or(PodIsolationError::UnknownSeat {
        pod_id: expected_pod_id,
        seat_id: envelope.seat_id,
    })?;
    if !ct_eq_bytes(&binding.expected_token, &envelope.session_token) {
        return Err(PodIsolationError::InvalidSessionToken {
            pod_id: expected_pod_id,
            seat_id: envelope.seat_id,
        });
    }
    Ok(())
}

/// Authoritative per-seat deck and hidden-zone snapshot inside a single pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodSeatDeckSnapshot {
    pub pod_id: u64,
    pub seat_id: u8,
    pub commanders: Vec<u32>,
    pub decklist_cards: Vec<u32>,
    pub hand_cards: Vec<u32>,
    pub library_top: Option<u32>,
    pub deck_count: u16,
    pub hand_count: u16,
}

/// Redacted per-seat snapshot safe to transmit to the requested viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedPodSeatSnapshot {
    pub pod_id: u64,
    pub seat_id: u8,
    pub commanders: Vec<u32>,
    pub decklist_cards: Vec<u32>,
    pub hand_cards: Vec<u32>,
    pub library_top: Option<u32>,
    pub deck_count: u16,
    pub hand_count: u16,
    pub redacted: bool,
}

/// Projects `snapshot` for `viewer_seat` inside `viewer_pod_id` using the
/// authoritative `ef_commander_lobby::DecklistPrivacyMode`.
///
/// Cross-pod views fail closed with [`PodIsolationError::CrossPodRejected`].
/// Hidden hand cards and library top card remain strictly owner-only even when
/// `privacy_mode == DecklistPrivacyMode::FullOpenDecklists`.
pub fn redact_pod_seat_snapshot(
    snapshot: &PodSeatDeckSnapshot,
    viewer_pod_id: u64,
    viewer_seat: Option<u8>,
    is_host_validator: bool,
    privacy_mode: DecklistPrivacyMode,
) -> Result<RedactedPodSeatSnapshot, PodIsolationError> {
    if viewer_pod_id != snapshot.pod_id {
        return Err(PodIsolationError::CrossPodRejected {
            expected_pod_id: snapshot.pod_id,
            got_pod_id: viewer_pod_id,
        });
    }

    let is_owner = viewer_seat == Some(snapshot.seat_id);
    let mask = decklist_projection_mask(privacy_mode, is_owner || is_host_validator);

    let commanders = if mask.exposes_commanders() {
        snapshot.commanders.clone()
    } else {
        Vec::new()
    };
    let decklist_cards = if mask.exposes_decklist_cards() {
        snapshot.decklist_cards.clone()
    } else {
        Vec::new()
    };
    let hand_cards = if is_owner {
        snapshot.hand_cards.clone()
    } else {
        Vec::new()
    };
    let library_top = if is_owner { snapshot.library_top } else { None };

    Ok(RedactedPodSeatSnapshot {
        pod_id: snapshot.pod_id,
        seat_id: snapshot.seat_id,
        commanders,
        decklist_cards,
        hand_cards,
        library_top,
        deck_count: snapshot.deck_count,
        hand_count: snapshot.hand_count,
        redacted: mask.is_redacted() || !is_owner,
    })
}

/// Outcome of evaluating an incoming sequence number against a 64-slot replay cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayCursorDecision {
    /// Sequence number is fresh, within bounds, and recorded in the cursor.
    Accept,
    /// Sequence number `0` is always forbidden.
    RejectZero,
    /// Sequence number was already accepted within the active 64-slot window.
    RejectDuplicate { incoming: u64 },
    /// Sequence number fell behind the active 64-slot sliding window.
    RejectStale { highest: u64, incoming: u64 },
    /// Sequence number jumped more than 64 slots ahead of the cursor.
    RejectForwardJump { highest: u64, incoming: u64 },
}

/// Pure transition function for the 64-slot sliding anti-replay sequence window.
///
/// Bit `0` of `seen_bitmap` represents `highest_seq`; bit `d` (`1..=63`)
/// represents `highest_seq - d`. Rejections never mutate state.
#[must_use]
pub const fn evaluate_replay_cursor(
    highest_seq: u64,
    seen_bitmap: u64,
    incoming: u64,
) -> (ReplayCursorDecision, u64, u64) {
    if incoming == 0 {
        return (ReplayCursorDecision::RejectZero, highest_seq, seen_bitmap);
    }
    if highest_seq == 0 {
        if incoming > RECONNECT_REPLAY_WINDOW_SIZE {
            return (
                ReplayCursorDecision::RejectForwardJump {
                    highest: 0,
                    incoming,
                },
                highest_seq,
                seen_bitmap,
            );
        }
        return (ReplayCursorDecision::Accept, incoming, 1u64);
    }
    if incoming > highest_seq {
        let delta = incoming - highest_seq;
        if delta > RECONNECT_REPLAY_WINDOW_SIZE {
            return (
                ReplayCursorDecision::RejectForwardJump {
                    highest: highest_seq,
                    incoming,
                },
                highest_seq,
                seen_bitmap,
            );
        }
        let next_bitmap = if delta == RECONNECT_REPLAY_WINDOW_SIZE {
            1u64
        } else {
            (seen_bitmap << delta) | 1u64
        };
        return (ReplayCursorDecision::Accept, incoming, next_bitmap);
    }
    let age = highest_seq - incoming;
    if age >= RECONNECT_REPLAY_WINDOW_SIZE {
        return (
            ReplayCursorDecision::RejectStale {
                highest: highest_seq,
                incoming,
            },
            highest_seq,
            seen_bitmap,
        );
    }
    let bit = 1u64 << age;
    if (seen_bitmap & bit) != 0 {
        return (
            ReplayCursorDecision::RejectDuplicate { incoming },
            highest_seq,
            seen_bitmap,
        );
    }
    (ReplayCursorDecision::Accept, highest_seq, seen_bitmap | bit)
}

/// Stateful per-seat 64-slot reconnect anti-replay cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodReplayCursor {
    highest_seq: u64,
    seen_bitmap: u64,
}

impl PodReplayCursor {
    /// Creates an empty replay cursor starting before sequence `1`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            highest_seq: 0,
            seen_bitmap: 0,
        }
    }

    /// Returns the highest accepted sequence number (`0` if none yet).
    #[must_use]
    pub const fn highest_seq(&self) -> u64 {
        self.highest_seq
    }

    /// Returns the active 64-slot seen bitmap relative to `highest_seq`.
    #[must_use]
    pub const fn seen_bitmap(&self) -> u64 {
        self.seen_bitmap
    }

    /// Evaluates and, iff accepted, records `incoming` in the sliding window.
    pub fn accept_seq(&mut self, incoming: u64) -> ReplayCursorDecision {
        let (decision, next_highest, next_bitmap) =
            evaluate_replay_cursor(self.highest_seq, self.seen_bitmap, incoming);
        self.highest_seq = next_highest;
        self.seen_bitmap = next_bitmap;
        decision
    }
}

/// Explicit per-seat vote for enabling Ante stakes in a 4-seat pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnteVote {
    /// Seat explicitly opted in to Ante stakes.
    OptIn,
    /// Seat explicitly declined Ante stakes.
    Decline,
    /// Seat has not submitted a vote yet (fails closed).
    Missing,
}

/// Deterministic unanimous 4-seat Ante consensus report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodAnteConsensusReport {
    pub pod_id: u64,
    pub ante_enabled: bool,
    pub opt_in_count: u8,
    pub decline_count: u8,
    pub missing_count: u8,
    pub starter_decks_protected: bool,
    pub learned_designs_protected: bool,
    pub digest_hex: String,
}

/// Evaluates unanimous 4-seat Ante opt-in consensus. Fails closed on any
/// decline or missing vote; starter decks and learned designs remain protected.
#[must_use]
pub fn evaluate_four_seat_ante_consensus(
    pod_id: u64,
    votes: [AnteVote; POD_ANTE_SEAT_COUNT],
) -> PodAnteConsensusReport {
    let mut opt_in_count: u8 = 0;
    let mut decline_count: u8 = 0;
    let mut missing_count: u8 = 0;
    let mut vote_bytes = [0u8; POD_ANTE_SEAT_COUNT];

    for (i, &vote) in votes.iter().enumerate() {
        vote_bytes[i] = match vote {
            AnteVote::OptIn => {
                opt_in_count += 1;
                1
            }
            AnteVote::Decline => {
                decline_count += 1;
                2
            }
            AnteVote::Missing => {
                missing_count += 1;
                0
            }
        };
    }

    let ante_enabled = opt_in_count == POD_ANTE_SEAT_COUNT as u8;
    let mut payload = Vec::with_capacity(48);
    payload.extend_from_slice(b"ef-multiplayer-pod-server::ante::v1");
    payload.extend_from_slice(&pod_id.to_le_bytes());
    payload.extend_from_slice(&vote_bytes);
    payload.push(u8::from(ante_enabled));
    let digest = fnv1a_64_bytes(&payload);

    PodAnteConsensusReport {
        pod_id,
        ante_enabled,
        opt_in_count,
        decline_count,
        missing_count,
        starter_decks_protected: true,
        learned_designs_protected: true,
        digest_hex: format!("{digest:016x}"),
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_replay_cursor_rejects_zero_stale_dup_and_large_jump() {
        let highest: u64 = kani::any();
        let seen: u64 = kani::any();
        let incoming: u64 = kani::any();
        let (decision, next_highest, next_seen) = evaluate_replay_cursor(highest, seen, incoming);

        if incoming == 0 {
            assert!(matches!(decision, ReplayCursorDecision::RejectZero));
            assert!(next_highest == highest && next_seen == seen);
        } else if highest == 0 && incoming > RECONNECT_REPLAY_WINDOW_SIZE {
            assert!(matches!(
                decision,
                ReplayCursorDecision::RejectForwardJump { .. }
            ));
            assert!(next_highest == highest && next_seen == seen);
        } else if highest > 0
            && incoming > highest
            && incoming - highest > RECONNECT_REPLAY_WINDOW_SIZE
        {
            assert!(matches!(
                decision,
                ReplayCursorDecision::RejectForwardJump { .. }
            ));
            assert!(next_highest == highest && next_seen == seen);
        } else if highest > 0
            && incoming <= highest
            && highest - incoming >= RECONNECT_REPLAY_WINDOW_SIZE
        {
            assert!(matches!(decision, ReplayCursorDecision::RejectStale { .. }));
            assert!(next_highest == highest && next_seen == seen);
        } else if highest > 0 && incoming <= highest && (seen & (1u64 << (highest - incoming))) != 0
        {
            assert!(matches!(
                decision,
                ReplayCursorDecision::RejectDuplicate { .. }
            ));
            assert!(next_highest == highest && next_seen == seen);
        } else {
            assert!(matches!(decision, ReplayCursorDecision::Accept));
            assert!(next_highest >= highest);
        }
    }

    #[kani::proof]
    fn proof_ante_consensus_requires_all_four_opt_ins() {
        let raw: [u8; 4] = [
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
        ];
        let map_vote = |b: u8| match b % 3 {
            0 => AnteVote::Missing,
            1 => AnteVote::OptIn,
            _ => AnteVote::Decline,
        };
        let votes = [
            map_vote(raw[0]),
            map_vote(raw[1]),
            map_vote(raw[2]),
            map_vote(raw[3]),
        ];
        let mut all_opt_in = true;
        let mut i = 0;
        while i < 4 {
            if !matches!(votes[i], AnteVote::OptIn) {
                all_opt_in = false;
            }
            i += 1;
        }
        let report = evaluate_four_seat_ante_consensus(7, votes);
        assert!(report.ante_enabled == all_opt_in);
        assert!(report.starter_decks_protected);
        assert!(report.learned_designs_protected);
        assert!(
            report.opt_in_count + report.decline_count + report.missing_count
                == POD_ANTE_SEAT_COUNT as u8
        );
    }
}
