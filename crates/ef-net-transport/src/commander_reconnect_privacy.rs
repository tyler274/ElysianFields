//! 4-player Commander reconnect state snapshot catch-up protocol, per-seat
//! packet privacy redaction, and anti-tamper monotonic sequence / replay-window
//! validator.
//!
//! Pure-integer, offline-only, `#![forbid(unsafe_code)]`, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `ef_mtg_politics::compute_ledger_digest_64`
//! (`ef_core::digest::fnv1a_64`) with zero local digest duplication.

use ef_mtg_politics::compute_ledger_digest_64;
use serde::{Deserialize, Serialize};

use crate::codec::POD_SEAT_COUNT;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const NET_RECONNECT_PRIVACY_KANI_HARNESS_COUNT: usize = 2;

/// Sliding replay-window width (bits tracked behind `highest_seq`).
pub const REPLAY_WINDOW_SIZE: u64 = 64;

// ---------------------------------------------------------------------------
// 1. Anti-tamper monotonic sequence number & replay-window validator
// ---------------------------------------------------------------------------

/// Reason an inbound reconnect or sync sequence number was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeqRejectReason {
    /// Sequence number `0` is reserved and never valid on the wire.
    ZeroSequence,
    /// Sequence number falls behind the 64-packet sliding replay window.
    TooOldStale,
    /// Sequence number was already accepted (duplicate / replay attempt).
    AlreadySeenReplay,
}

/// Pure scalar replay-window check used by zero-escape Kani proofs.
///
/// Returns `Ok((next_highest, next_bitmap))` when `seq` is fresh and accepted,
/// or `Err(SeqRejectReason)` on zero, stale, or replayed sequence numbers.
pub const fn validate_replay_window_seq(
    highest_seq: u64,
    seen_bitmap: u64,
    seq: u64,
) -> Result<(u64, u64), SeqRejectReason> {
    if seq == 0 {
        return Err(SeqRejectReason::ZeroSequence);
    }
    if highest_seq == 0 {
        // First valid packet initializes window with bit 0 marking `seq`.
        return Ok((seq, 1));
    }
    if seq > highest_seq {
        let shift = seq - highest_seq;
        let next_bitmap = if shift >= REPLAY_WINDOW_SIZE {
            1
        } else {
            (seen_bitmap << shift) | 1
        };
        return Ok((seq, next_bitmap));
    }
    let age = highest_seq - seq;
    if age >= REPLAY_WINDOW_SIZE {
        return Err(SeqRejectReason::TooOldStale);
    }
    let mask = 1_u64 << age;
    if (seen_bitmap & mask) != 0 {
        return Err(SeqRejectReason::AlreadySeenReplay);
    }
    Ok((highest_seq, seen_bitmap | mask))
}

/// Stateful anti-tamper sequence and replay-window validator for one peer stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SeqReplayValidator {
    /// Highest accepted sequence number (`0` before first packet).
    pub highest_seq: u64,
    /// Bit `k` indicates whether `highest_seq - k` has already been accepted.
    pub seen_bitmap: u64,
    /// Count of accepted packets.
    pub accepted_count: u64,
    /// Count of rejected stale/zero/replayed packets.
    pub rejected_count: u64,
}

impl SeqReplayValidator {
    /// Creates an empty sequence validator.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            highest_seq: 0,
            seen_bitmap: 0,
            accepted_count: 0,
            rejected_count: 0,
        }
    }

    /// Validates and records `seq`, mutating the sliding replay window only on accept.
    pub fn check_and_record(&mut self, seq: u64) -> Result<(), SeqRejectReason> {
        match validate_replay_window_seq(self.highest_seq, self.seen_bitmap, seq) {
            Ok((next_hi, next_bm)) => {
                self.highest_seq = next_hi;
                self.seen_bitmap = next_bm;
                self.accepted_count = self.accepted_count.saturating_add(1);
                Ok(())
            }
            Err(reason) => {
                self.rejected_count = self.rejected_count.saturating_add(1);
                Err(reason)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Per-seat packet privacy redaction
// ---------------------------------------------------------------------------

/// Authoritative server-side snapshot of one seat before wire redaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthoritativeSeatState {
    /// Seat index (`0..4`).
    pub owner_seat: u8,
    /// Current life total (public).
    pub life_total: i32,
    /// Publicly visible commanders in the command zone.
    pub public_commanders: Vec<String>,
    /// Publicly visible battlefield permanent names.
    pub public_battlefield: Vec<String>,
    /// Publicly visible graveyard card names.
    pub public_graveyard: Vec<String>,
    /// Private hand card names (owner only).
    pub hand_cards: Vec<String>,
    /// Private library order top-to-bottom (never sent to non-owners).
    pub library_order: Vec<String>,
    /// Face-down permanent identities (owner only).
    pub face_down_permanents: Vec<String>,
    /// Private 99/100-card decklist (owner or when `decklists_visible == true`).
    pub private_decklist: Vec<String>,
}

/// Counts of hidden-zone elements permitted for transmission to a recipient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenZoneExposureCounts {
    /// Exposed hand entries.
    pub hand_len: usize,
    /// Exposed library order entries.
    pub library_len: usize,
    /// Exposed face-down identities.
    pub face_down_len: usize,
    /// Exposed private decklist entries.
    pub decklist_len: usize,
}

/// Pure scalar hidden-zone exposure policy used by zero-escape Kani proofs.
///
/// - Owner (`recipient_seat == Some(owner_seat)`): sees own hand, face-down
///   identities, and decklist (still omits secret library order).
/// - Non-owner or spectator (`recipient_seat != Some(owner_seat)`):
///   - When `decklists_visible == false`: ALL four hidden payloads are strictly `0`.
///   - When `decklists_visible == true`: only `private_decklist` opens; hand,
///     library order, and face-down identities remain strictly `0`.
#[must_use]
pub const fn compute_reconnect_hidden_counts(
    recipient_seat: Option<u8>,
    owner_seat: u8,
    decklists_visible: bool,
    hand_len: usize,
    library_len: usize,
    face_down_len: usize,
    decklist_len: usize,
) -> HiddenZoneExposureCounts {
    let _ = library_len; // Server never exposes library order during reconnect.
    let is_owner = match recipient_seat {
        Some(seat) => seat == owner_seat,
        None => false,
    };
    if is_owner {
        HiddenZoneExposureCounts {
            hand_len,
            library_len: 0,
            face_down_len,
            decklist_len,
        }
    } else if decklists_visible {
        HiddenZoneExposureCounts {
            hand_len: 0,
            library_len: 0,
            face_down_len: 0,
            decklist_len,
        }
    } else {
        HiddenZoneExposureCounts {
            hand_len: 0,
            library_len: 0,
            face_down_len: 0,
            decklist_len: 0,
        }
    }
}

/// Wire-safe, seat-redacted snapshot emitted during reconnect catch-up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedReconnectSeat {
    /// Owner seat index (`0..4`).
    pub owner_seat: u8,
    /// Public life total.
    pub life_total: i32,
    /// Public commanders.
    pub public_commanders: Vec<String>,
    /// Public battlefield permanents.
    pub public_battlefield: Vec<String>,
    /// Public graveyard.
    pub public_graveyard: Vec<String>,
    /// Opaque hand count.
    pub hand_count: usize,
    /// Opaque library count.
    pub library_count: usize,
    /// Opaque face-down count.
    pub face_down_count: usize,
    /// Opaque decklist count.
    pub decklist_size: usize,
    /// Redacted hand cards.
    pub visible_hand_cards: Vec<String>,
    /// Redacted library order (always empty on reconnect).
    pub visible_library_order: Vec<String>,
    /// Redacted face-down permanent identities.
    pub visible_face_down: Vec<String>,
    /// Redacted decklist cards.
    pub visible_decklist: Vec<String>,
}

/// Applies strict per-seat privacy redaction to a single authoritative seat state.
#[must_use]
pub fn redact_seat_for_reconnect(
    state: &AuthoritativeSeatState,
    recipient_seat: Option<u8>,
    decklists_visible: bool,
) -> RedactedReconnectSeat {
    let counts = compute_reconnect_hidden_counts(
        recipient_seat,
        state.owner_seat,
        decklists_visible,
        state.hand_cards.len(),
        state.library_order.len(),
        state.face_down_permanents.len(),
        state.private_decklist.len(),
    );
    RedactedReconnectSeat {
        owner_seat: state.owner_seat,
        life_total: state.life_total,
        public_commanders: state.public_commanders.clone(),
        public_battlefield: state.public_battlefield.clone(),
        public_graveyard: state.public_graveyard.clone(),
        hand_count: state.hand_cards.len(),
        library_count: state.library_order.len(),
        face_down_count: state.face_down_permanents.len(),
        decklist_size: state.private_decklist.len(),
        visible_hand_cards: if counts.hand_len > 0 {
            state.hand_cards.clone()
        } else {
            Vec::new()
        },
        visible_library_order: Vec::new(),
        visible_face_down: if counts.face_down_len > 0 {
            state.face_down_permanents.clone()
        } else {
            Vec::new()
        },
        visible_decklist: if counts.decklist_len > 0 {
            state.private_decklist.clone()
        } else {
            Vec::new()
        },
    }
}

// ---------------------------------------------------------------------------
// 3. 4-player Commander reconnect catch-up bundle
// ---------------------------------------------------------------------------

/// Verified, privacy-redacted 4-seat catch-up packet bundle for a reconnecting peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderReconnectBundle {
    /// Target recipient seat (`None` for spectators).
    pub recipient_seat: Option<u8>,
    /// Authoritative server tick captured by this snapshot.
    pub server_tick: u64,
    /// Monotonic sequence number verified for this bundle.
    pub sequence_no: u64,
    /// Whether full decklists were legally revealed by lobby rules.
    pub decklists_visible: bool,
    /// Number of deltas required after this snapshot to reach live parity.
    pub catchup_delta_count: u32,
    /// Privacy-redacted state for all 4 Commander pod seats.
    pub seats: [RedactedReconnectSeat; POD_SEAT_COUNT],
    /// Deterministic 16-hex FNV-1a digest reusing `ef_mtg_politics::compute_ledger_digest_64`.
    pub bundle_digest_hex: String,
}

/// Validates `sequence_no` against `validator` and emits a strictly redacted
/// 4-seat reconnect catch-up bundle.
pub fn build_4seat_reconnect_bundle(
    validator: &mut SeqReplayValidator,
    sequence_no: u64,
    server_tick: u64,
    catchup_delta_count: u32,
    recipient_seat: Option<u8>,
    decklists_visible: bool,
    authoritative_seats: &[AuthoritativeSeatState; POD_SEAT_COUNT],
) -> Result<CommanderReconnectBundle, SeqRejectReason> {
    validator.check_and_record(sequence_no)?;
    let seats = [
        redact_seat_for_reconnect(&authoritative_seats[0], recipient_seat, decklists_visible),
        redact_seat_for_reconnect(&authoritative_seats[1], recipient_seat, decklists_visible),
        redact_seat_for_reconnect(&authoritative_seats[2], recipient_seat, decklists_visible),
        redact_seat_for_reconnect(&authoritative_seats[3], recipient_seat, decklists_visible),
    ];

    let mut payload = format!(
        "RECONNECT4P:{server_tick}:{sequence_no}:{}:{}:{catchup_delta_count}:",
        recipient_seat.unwrap_or(255),
        u8::from(decklists_visible)
    );
    for s in &seats {
        payload.push_str(&format!(
            "{}:{}:{}:{}:{}:{}:{}:{};",
            s.owner_seat,
            s.life_total,
            s.hand_count,
            s.library_count,
            s.visible_hand_cards.len(),
            s.visible_library_order.len(),
            s.visible_face_down.len(),
            s.visible_decklist.len()
        ));
    }
    let bundle_digest_hex = format!("{:016x}", compute_ledger_digest_64(payload.as_bytes()));

    Ok(CommanderReconnectBundle {
        recipient_seat,
        server_tick,
        sequence_no,
        decklists_visible,
        catchup_delta_count,
        seats,
        bundle_digest_hex,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: zero, stale, or already-seen sequence numbers are always rejected.
    #[kani::proof]
    fn proof_stale_or_replayed_seq_always_rejected() {
        let highest: u64 = kani::any();
        let bitmap: u64 = kani::any();
        let seq: u64 = kani::any();

        let res = validate_replay_window_seq(highest, bitmap, seq);
        if seq == 0 {
            assert_eq!(res, Err(SeqRejectReason::ZeroSequence));
        } else if highest > 0 && seq <= highest {
            let age = highest - seq;
            if age >= REPLAY_WINDOW_SIZE {
                assert_eq!(res, Err(SeqRejectReason::TooOldStale));
            } else if (bitmap & (1_u64 << age)) != 0 {
                assert_eq!(res, Err(SeqRejectReason::AlreadySeenReplay));
            } else {
                assert!(res.is_ok());
            }
        } else {
            assert!(res.is_ok());
        }
    }

    /// Zero-escape proof: hidden-zone payloads are strictly empty when
    /// `recipient != owner && !decklists_visible`.
    #[kani::proof]
    fn proof_hidden_zones_empty_when_non_owner_and_decklists_hidden() {
        let has_recipient: bool = kani::any();
        let recipient_raw: u8 = kani::any();
        let owner: u8 = kani::any();
        let hand_len: usize = kani::any();
        let lib_len: usize = kani::any();
        let face_down_len: usize = kani::any();
        let decklist_len: usize = kani::any();
        let recipient = if has_recipient {
            Some(recipient_raw)
        } else {
            None
        };
        let counts = compute_reconnect_hidden_counts(
            recipient,
            owner,
            false,
            hand_len,
            lib_len,
            face_down_len,
            decklist_len,
        );
        if recipient != Some(owner) {
            assert_eq!(counts.hand_len, 0);
            assert_eq!(counts.library_len, 0);
            assert_eq!(counts.face_down_len, 0);
            assert_eq!(counts.decklist_len, 0);
        }
    }
}
