//! Privacy redaction gate, per-seat anti-replay sequence window, constant-time
//! session-token comparison, and Commercial voice fallback enforcement for
//! relayed WebSocket multiplayer frames.
//!
//! Pure integer math, zero floats, zero `unsafe`, zero `std::time`/`rand`/`HashMap`,
//! `wasm32`-clean, reuses `ef_commander_tcp_net::fnv1a_64` (`ef_core::digest`).

pub use ef_commander_dedicated_server::DecklistVisibility;
use ef_commander_tcp_net::fnv1a_64;
use serde::{Deserialize, Serialize};

/// Locked commercial-safe narrator fallback voice UUID for relayed dialogue frames.
pub const GATEWAY_FALLBACK_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

/// Sliding anti-replay window width in packets (`64`-bit bitmap).
pub const GATEWAY_REPLAY_WINDOW_SIZE: u64 = 64;

/// Default maximum forward sequence jump aligned with dedicated server (`64`).
pub const DEFAULT_MAX_FORWARD_SEQ_JUMP: u64 = GATEWAY_REPLAY_WINDOW_SIZE;

/// Distribution licensing mode applied to relayed dialogue voice metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GatewayVoiceProfile {
    Commercial,
    NonCommercial,
}

/// Returns `true` when the recipient is authorized to inspect `decklist_cards`.
#[must_use]
pub const fn can_view_decklist_payload(
    visibility: DecklistVisibility,
    is_owner: bool,
    is_host_validator: bool,
) -> bool {
    is_owner || is_host_validator || matches!(visibility, DecklistVisibility::Open)
}

/// Authoritative decklist and hidden-zone frame before recipient redaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayDecklistFrame {
    pub owner_seat: u8,
    pub deck_card_count: u16,
    pub commanders: Vec<String>,
    pub decklist_cards: Vec<String>,
    pub hand_cards: Vec<String>,
    pub library_order: Vec<String>,
}

/// Recipient-safe redacted decklist frame emitted over WebSocket relays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedGatewayDecklistFrame {
    pub owner_seat: u8,
    pub deck_card_count: u16,
    pub commanders: Vec<String>,
    pub decklist_cards: Vec<String>,
    pub hand_cards: Vec<String>,
    pub library_order: Vec<String>,
    pub decklist_redacted: bool,
    pub hidden_zones_redacted: bool,
}

/// Redacts a decklist frame for a recipient seat according to visibility and role.
///
/// - Under `DecklistVisibility::Closed`, non-owners without host-validator role
///   receive empty `decklist_cards`, and receive empty `commanders` unless
///   `reveal_commanders_only` is explicitly enabled.
/// - Non-owners never receive `hand_cards` or `library_order` under any visibility mode.
#[must_use]
pub fn redact_gateway_decklist_frame(
    frame: &GatewayDecklistFrame,
    visibility: DecklistVisibility,
    recipient_seat: Option<u8>,
    is_host_validator: bool,
    reveal_commanders_only: bool,
) -> RedactedGatewayDecklistFrame {
    let is_owner = recipient_seat == Some(frame.owner_seat);
    let show_decklist = can_view_decklist_payload(visibility, is_owner, is_host_validator);
    let show_commanders = show_decklist || reveal_commanders_only;
    let decklist_cards = if show_decklist {
        frame.decklist_cards.clone()
    } else {
        Vec::new()
    };
    let commanders = if show_commanders {
        frame.commanders.clone()
    } else {
        Vec::new()
    };
    let (hand_cards, library_order, hidden_zones_redacted) = if is_owner {
        (frame.hand_cards.clone(), frame.library_order.clone(), false)
    } else {
        (Vec::new(), Vec::new(), true)
    };
    RedactedGatewayDecklistFrame {
        owner_seat: frame.owner_seat,
        deck_card_count: frame.deck_card_count,
        commanders,
        decklist_cards,
        hand_cards,
        library_order,
        decklist_redacted: !show_decklist,
        hidden_zones_redacted,
    }
}

/// Deterministic decision emitted by [`SeatReplayWindow::check_and_advance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatSeqDecision {
    Accepted,
    RejectedZero,
    RejectedTooOldStale,
    RejectedDuplicateReplay,
    RejectedFutureJump,
}

/// Per-seat sliding-window anti-replay sequence guard (`64`-packet bitmap).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatReplayWindow {
    pub highest_seq: u64,
    pub seen_bitmap: u64,
    pub max_forward_jump: u64,
}

impl Default for SeatReplayWindow {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_FORWARD_SEQ_JUMP)
    }
}

impl SeatReplayWindow {
    /// Creates an empty replay window with the given forward-jump cap (floored at `1`).
    #[must_use]
    pub const fn new(max_forward_jump: u64) -> Self {
        let cap = if max_forward_jump == 0 {
            1
        } else {
            max_forward_jump
        };
        Self {
            highest_seq: 0,
            seen_bitmap: 0,
            max_forward_jump: cap,
        }
    }

    /// Validates `seq` against the replay window and records it when accepted.
    pub const fn check_and_advance(&mut self, seq: u64) -> SeatSeqDecision {
        if seq == 0 {
            return SeatSeqDecision::RejectedZero;
        }
        if self.highest_seq == 0 {
            self.highest_seq = seq;
            self.seen_bitmap = 1;
            return SeatSeqDecision::Accepted;
        }
        if seq > self.highest_seq {
            let delta = seq - self.highest_seq;
            if delta > self.max_forward_jump {
                return SeatSeqDecision::RejectedFutureJump;
            }
            if delta >= GATEWAY_REPLAY_WINDOW_SIZE {
                self.seen_bitmap = 1;
            } else {
                self.seen_bitmap = (self.seen_bitmap << delta) | 1;
            }
            self.highest_seq = seq;
            SeatSeqDecision::Accepted
        } else {
            let age = self.highest_seq - seq;
            if age >= GATEWAY_REPLAY_WINDOW_SIZE {
                return SeatSeqDecision::RejectedTooOldStale;
            }
            let mask = 1u64 << age;
            if (self.seen_bitmap & mask) != 0 {
                return SeatSeqDecision::RejectedDuplicateReplay;
            }
            self.seen_bitmap |= mask;
            SeatSeqDecision::Accepted
        }
    }
}

/// Constant-time, length-safe byte slice equality check with zero early exit on mismatch.
#[must_use]
pub const fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    let mut diff: u8 = if a.len() == b.len() { 0 } else { 1 };
    let min_len = if a.len() < b.len() { a.len() } else { b.len() };
    let mut i = 0;
    while i < min_len {
        diff |= a[i] ^ b[i];
        i += 1;
    }
    diff == 0
}

/// Audio/voice metadata attached to relayed dialogue WebSocket frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayDialogueVoiceMeta {
    pub speaker_id: String,
    pub voice_uuid: String,
    pub non_commercial_only: bool,
    pub fallback_voice_uuid: String,
    pub used_fallback: bool,
}

/// Validates strict `8-4-4-4-12` ASCII hexadecimal UUID syntax.
#[must_use]
pub fn is_valid_uuid_syntax(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (idx, &b) in bytes.iter().enumerate() {
        if matches!(idx, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Enforces commercial voice licensing and strict UUID fallback narrator gating on relayed frames.
#[must_use]
pub fn sanitize_relayed_voice_meta(
    meta: &GatewayDialogueVoiceMeta,
    profile: GatewayVoiceProfile,
) -> GatewayDialogueVoiceMeta {
    let fallback_trimmed = meta.fallback_voice_uuid.trim();
    let voice_trimmed = meta.voice_uuid.trim();
    let safe_fallback = if is_valid_uuid_syntax(fallback_trimmed) {
        fallback_trimmed.to_owned()
    } else {
        GATEWAY_FALLBACK_NARRATOR_UUID.to_owned()
    };
    let needs_fallback = matches!(profile, GatewayVoiceProfile::Commercial)
        && (meta.non_commercial_only || !is_valid_uuid_syntax(voice_trimmed));

    if needs_fallback {
        GatewayDialogueVoiceMeta {
            speaker_id: "aha_narrator".to_owned(),
            voice_uuid: GATEWAY_FALLBACK_NARRATOR_UUID.to_owned(),
            non_commercial_only: false,
            fallback_voice_uuid: GATEWAY_FALLBACK_NARRATOR_UUID.to_owned(),
            used_fallback: true,
        }
    } else {
        let enforced_fallback = if matches!(profile, GatewayVoiceProfile::Commercial) {
            GATEWAY_FALLBACK_NARRATOR_UUID.to_owned()
        } else {
            safe_fallback
        };
        GatewayDialogueVoiceMeta {
            speaker_id: meta.speaker_id.clone(),
            voice_uuid: voice_trimmed.to_owned(),
            non_commercial_only: meta.non_commercial_only,
            fallback_voice_uuid: enforced_fallback,
            used_fallback: false,
        }
    }
}

#[derive(Serialize)]
struct GatewayPrivacyDigestPayload<'a> {
    frame: &'a RedactedGatewayDecklistFrame,
    voice: &'a GatewayDialogueVoiceMeta,
    highest_seq: u64,
}

/// Computes a deterministic 16-hex FNV-1a digest over canonical JSON serialization of
/// the full redacted frame (including commanders, decklist, hand, and library), voice
/// metadata, and highest accepted sequence number.
#[must_use]
pub fn gateway_privacy_digest_hex(
    frame: &RedactedGatewayDecklistFrame,
    voice: &GatewayDialogueVoiceMeta,
    highest_seq: u64,
) -> String {
    let payload = GatewayPrivacyDigestPayload {
        frame,
        voice,
        highest_seq,
    };
    let encoded = serde_json::to_vec(&payload).unwrap_or_default();
    format!("{:016x}", fnv1a_64(&encoded))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally across symbolic `(highest_seq, seen_bitmap, incoming)` that
    /// `SeatReplayWindow` enforces all four rejection branches (`Zero`, `FutureJump`,
    /// `TooOldStale`, and `DuplicateReplay`).
    #[kani::proof]
    fn verify_replay_window_rejects_zero_stale_and_duplicate() {
        let highest: u64 = kani::any();
        let bitmap: u64 = kani::any();
        let incoming: u64 = kani::any();
        let mut win = SeatReplayWindow {
            highest_seq: highest,
            seen_bitmap: bitmap,
            max_forward_jump: DEFAULT_MAX_FORWARD_SEQ_JUMP,
        };
        let decision = win.check_and_advance(incoming);
        if incoming == 0 {
            assert!(decision == SeatSeqDecision::RejectedZero);
        } else if highest == 0 {
            assert!(decision == SeatSeqDecision::Accepted);
        } else if incoming > highest {
            let delta = incoming - highest;
            if delta > DEFAULT_MAX_FORWARD_SEQ_JUMP {
                assert!(decision == SeatSeqDecision::RejectedFutureJump);
            } else {
                assert!(decision == SeatSeqDecision::Accepted);
            }
        } else {
            let age = highest - incoming;
            if age >= GATEWAY_REPLAY_WINDOW_SIZE {
                assert!(decision == SeatSeqDecision::RejectedTooOldStale);
            } else if (bitmap & (1u64 << age)) != 0 {
                assert!(decision == SeatSeqDecision::RejectedDuplicateReplay);
            } else {
                assert!(decision == SeatSeqDecision::Accepted);
            }
        }
    }

    /// Proves unconditionally that closed decklists are never visible to non-owner,
    /// non-host recipients, while owners and host validators retain full access.
    #[kani::proof]
    fn verify_closed_decklist_visibility_access_control() {
        let is_owner: bool = kani::any();
        let is_host_validator: bool = kani::any();
        let is_open: bool = kani::any();
        let vis = if is_open {
            DecklistVisibility::Open
        } else {
            DecklistVisibility::Closed
        };
        let allowed = can_view_decklist_payload(vis, is_owner, is_host_validator);
        if !is_owner && !is_host_validator && !is_open {
            assert!(!allowed);
        }
        if is_owner || is_host_validator {
            assert!(allowed);
        }
    }
}
