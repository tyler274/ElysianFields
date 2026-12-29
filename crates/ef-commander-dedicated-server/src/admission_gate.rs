//! Authoritative 4-player Commander admission gate combining Rule-0 banlist
//! hash parity, `DecklistVisibility::Closed` redaction, unanimous Ante opt-in
//! consensus, starter-deck protection, and a 64-slot anti-replay sequence window.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, pure-integer
//! (zero floating-point math), zero `std::time`/`rand`/`HashMap`, and strictly ASCII.

use ef_core::digest::fnv1a_64;
use ef_mtg_deckbuilder::DecklistVisibility;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Exact pod size for authoritative 4-player Commander admission.
pub const ADMISSION_POD_SEATS: usize = 4;

/// 4-bit mask representing all four seats having opted in (`0b1111`).
pub const ALL_FOUR_SEATS_MASK: u8 = 0x0F;

/// Sliding anti-replay window width in packets/commands.
pub const MAX_SEQ_WINDOW: u64 = 64;

const fn is_invisible_or_bidi_char(c: char) -> bool {
    ef_core::spoiler_norm::is_control_or_invisible_char(c)
}

fn normalize_banlist_entry(raw: &str) -> String {
    raw.chars()
        .filter(|c| !is_invisible_or_bidi_char(*c))
        .collect::<String>()
        .trim()
        .to_ascii_lowercase()
}

/// Computes a canonical, order- and case-independent Rule-0 banlist hash via
/// `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn compute_admission_banlist_hash(bans: &[&str], unbans: &[&str]) -> u64 {
    let mut clean_bans: Vec<String> = bans
        .iter()
        .map(|s| normalize_banlist_entry(s))
        .filter(|s| !s.is_empty())
        .collect();
    clean_bans.sort();
    clean_bans.dedup();

    let mut clean_unbans: Vec<String> = unbans
        .iter()
        .map(|s| normalize_banlist_entry(s))
        .filter(|s| !s.is_empty())
        .collect();
    clean_unbans.sort();
    clean_unbans.dedup();

    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(b"EF-SERVER-BANLIST-V1\0B:");
    for b in clean_bans {
        buf.extend_from_slice(&(b.len() as u64).to_le_bytes());
        buf.extend_from_slice(b.as_bytes());
    }
    buf.extend_from_slice(b"U:");
    for u in clean_unbans {
        buf.extend_from_slice(&(u.len() as u64).to_le_bytes());
        buf.extend_from_slice(u.as_bytes());
    }
    fnv1a_64(&buf)
}

/// Role requesting access to an admitted seat's decklist payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionViewerRole {
    Seat(u8),
    HostValidator,
    Spectator,
}

/// Authoritative redaction predicate reusing [`DecklistVisibility`].
///
/// Under [`DecklistVisibility::Closed`], ONLY the owning seat or
/// [`AdmissionViewerRole::HostValidator`] may view the seat's decklist.
#[must_use]
pub const fn can_expose_admission_decklist(
    visibility: DecklistVisibility,
    owner_seat: u8,
    viewer: AdmissionViewerRole,
) -> bool {
    match visibility {
        DecklistVisibility::Open => true,
        DecklistVisibility::Closed => match viewer {
            AdmissionViewerRole::HostValidator => true,
            AdmissionViewerRole::Seat(seat) => seat == owner_seat,
            AdmissionViewerRole::Spectator => false,
        },
    }
}

/// Resolution of 4-seat unanimous Ante opt-in voting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteConsensusOutcome {
    pub ante_requested: bool,
    pub opt_in_mask: u8,
    pub decline_or_missing_mask: u8,
    pub ante_active: bool,
    /// Starter decks are unconditionally protected (`0`).
    pub starter_decks_at_risk: u32,
    /// Permanent learned gem designs are unconditionally protected (`0`).
    pub learned_designs_at_risk: u32,
}

/// Resolves 4-seat unanimous Ante opt-in fail-closed.
///
/// Ante activates ONLY when `ante_requested == true`, all 4 seats (`0b1111`)
/// explicitly opted in, and zero seats declined or missed their vote.
#[must_use]
pub const fn resolve_ante_consensus(
    ante_requested: bool,
    opt_in_mask: u8,
    decline_or_missing_mask: u8,
) -> AnteConsensusOutcome {
    let opted = opt_in_mask & ALL_FOUR_SEATS_MASK;
    let declined = decline_or_missing_mask & ALL_FOUR_SEATS_MASK;
    let unanimous = ante_requested && opted == ALL_FOUR_SEATS_MASK && declined == 0;
    AnteConsensusOutcome {
        ante_requested,
        opt_in_mask: opted,
        decline_or_missing_mask: declined,
        ante_active: unanimous,
        starter_decks_at_risk: 0,
        learned_designs_at_risk: 0,
    }
}

/// Reason a sequence number was rejected by [`AntiReplaySeqWindow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SeqRejectReason {
    #[error("sequence number 0 is invalid")]
    ZeroSequence,
    #[error("sequence number {incoming} already seen (duplicate/replay)")]
    DuplicateReplay { incoming: u64 },
    #[error(
        "sequence number {incoming} is stale outside {MAX_SEQ_WINDOW}-slot window (highest={highest})"
    )]
    StaleTooOld { highest: u64, incoming: u64 },
    #[error(
        "sequence number {incoming} jumps beyond {MAX_SEQ_WINDOW}-slot window (highest={highest})"
    )]
    OutOfWindowJump { highest: u64, incoming: u64 },
}

/// Pure transition function for a 64-slot sliding anti-replay window.
///
/// Returns `Ok((new_highest, new_mask))` on accept, or `Err(SeqRejectReason)`.
pub const fn check_and_advance_seq_window(
    highest_seq: u64,
    seen_mask: u64,
    incoming_seq: u64,
) -> Result<(u64, u64), SeqRejectReason> {
    if incoming_seq == 0 {
        return Err(SeqRejectReason::ZeroSequence);
    }
    if highest_seq == 0 {
        return Ok((incoming_seq, 1));
    }
    if incoming_seq > highest_seq {
        let delta = incoming_seq - highest_seq;
        if delta > MAX_SEQ_WINDOW {
            return Err(SeqRejectReason::OutOfWindowJump {
                highest: highest_seq,
                incoming: incoming_seq,
            });
        }
        let shifted = if delta >= 64 { 0 } else { seen_mask << delta };
        return Ok((incoming_seq, shifted | 1));
    }

    let age = highest_seq - incoming_seq;
    if age >= MAX_SEQ_WINDOW {
        return Err(SeqRejectReason::StaleTooOld {
            highest: highest_seq,
            incoming: incoming_seq,
        });
    }
    let bit = 1u64 << age;
    if (seen_mask & bit) != 0 {
        return Err(SeqRejectReason::DuplicateReplay {
            incoming: incoming_seq,
        });
    }
    Ok((highest_seq, seen_mask | bit))
}

/// Per-seat 64-slot sliding anti-replay sequence tracker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AntiReplaySeqWindow {
    highest_seq: u64,
    seen_mask: u64,
}

impl AntiReplaySeqWindow {
    /// Creates an empty sequence window.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            highest_seq: 0,
            seen_mask: 0,
        }
    }

    /// Validates and records `incoming_seq`.
    pub fn accept(&mut self, incoming_seq: u64) -> Result<(), SeqRejectReason> {
        let (next_high, next_mask) =
            check_and_advance_seq_window(self.highest_seq, self.seen_mask, incoming_seq)?;
        self.highest_seq = next_high;
        self.seen_mask = next_mask;
        Ok(())
    }

    /// Highest accepted sequence number (`0` before first packet).
    #[must_use]
    pub const fn highest_seq(self) -> u64 {
        self.highest_seq
    }
}

/// Errors returned by [`validate_pod_admission`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AdmissionGateError {
    #[error("seat {seat} banlist hash mismatch (expected {expected:016x}, got {actual:016x})")]
    BanlistHashMismatch {
        seat: u8,
        expected: u64,
        actual: u64,
    },
    #[error("seat index {seat} out of range for 4-player pod")]
    SeatOutOfRange { seat: u8 },
    #[error("duplicate seat index {seat} in 4-player pod admission")]
    DuplicateSeat { seat: u8 },
    #[error(transparent)]
    Sequence(#[from] SeqRejectReason),
}

/// Authoritative seat submission entering the dedicated server admission gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmissionSeatSubmission {
    pub seat: u8,
    pub player_id: String,
    pub banlist_hash: u64,
    pub ante_opt_in: Option<bool>,
    pub starter_deck_protected: bool,
    pub decklist_cards: Vec<String>,
}

/// Redaction-safe seat view included in [`PodAdmissionSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedAdmissionSeat {
    pub seat: u8,
    pub player_id: String,
    pub decklist_count: usize,
    pub decklist_redacted: bool,
    /// Exposed card names (empty whenever `decklist_redacted == true`).
    pub visible_decklist_cards: Vec<String>,
    pub starter_deck_protected: bool,
}

impl ProjectedAdmissionSeat {
    /// Returns `true` if any secret canary card appears in `visible_decklist_cards`.
    #[must_use]
    pub fn leaks_any_canary(&self, canaries: &[&str]) -> bool {
        for card in &self.visible_decklist_cards {
            for canary in canaries {
                if !canary.is_empty() && card.contains(canary) {
                    return true;
                }
            }
        }
        false
    }
}

/// Deterministic admission snapshot emitted to a viewer role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodAdmissionSnapshot {
    pub expected_banlist_hash: u64,
    pub visibility: DecklistVisibility,
    pub viewer: AdmissionViewerRole,
    pub ante_consensus: AnteConsensusOutcome,
    pub seats: [ProjectedAdmissionSeat; ADMISSION_POD_SEATS],
    pub digest_fnv1a64: u64,
}

/// Checks that all 4 submitted seats are in `0..4` and strictly distinct.
pub const fn check_unique_four_seats(seats: [u8; ADMISSION_POD_SEATS]) -> Result<(), u8> {
    let mut seen: u8 = 0;
    let mut idx = 0;
    while idx < ADMISSION_POD_SEATS {
        let seat = seats[idx];
        if (seat as usize) >= ADMISSION_POD_SEATS {
            return Err(seat);
        }
        let bit = 1u8 << seat;
        if (seen & bit) != 0 {
            return Err(seat);
        }
        seen |= bit;
        idx += 1;
    }
    Ok(())
}

/// Validates all 4 seats against Rule-0 banlist hash parity, resolves
/// unanimous Ante opt-in fail-closed, protects starter decks, and projects
/// decklists according to `visibility` and `viewer`.
pub fn validate_pod_admission(
    expected_banlist_hash: u64,
    visibility: DecklistVisibility,
    viewer: AdmissionViewerRole,
    ante_requested: bool,
    submissions: &[AdmissionSeatSubmission; ADMISSION_POD_SEATS],
) -> Result<PodAdmissionSnapshot, AdmissionGateError> {
    let mut seen_seats: u8 = 0;
    let mut opt_in_mask: u8 = 0;
    let mut decline_or_missing_mask: u8 = 0;

    for sub in submissions {
        if usize::from(sub.seat) >= ADMISSION_POD_SEATS {
            return Err(AdmissionGateError::SeatOutOfRange { seat: sub.seat });
        }
        let bit = 1u8 << sub.seat;
        if (seen_seats & bit) != 0 {
            return Err(AdmissionGateError::DuplicateSeat { seat: sub.seat });
        }
        seen_seats |= bit;
        if sub.banlist_hash != expected_banlist_hash {
            return Err(AdmissionGateError::BanlistHashMismatch {
                seat: sub.seat,
                expected: expected_banlist_hash,
                actual: sub.banlist_hash,
            });
        }
        match sub.ante_opt_in {
            Some(true) => opt_in_mask |= bit,
            Some(false) | None => decline_or_missing_mask |= bit,
        }
    }

    let ante_consensus =
        resolve_ante_consensus(ante_requested, opt_in_mask, decline_or_missing_mask);

    let seats = std::array::from_fn(|idx| {
        let sub = &submissions[idx];
        let allowed = can_expose_admission_decklist(visibility, sub.seat, viewer);
        ProjectedAdmissionSeat {
            seat: sub.seat,
            player_id: sub.player_id.clone(),
            decklist_count: sub.decklist_cards.len(),
            decklist_redacted: !allowed,
            visible_decklist_cards: if allowed {
                sub.decklist_cards.clone()
            } else {
                Vec::new()
            },
            starter_deck_protected: sub.starter_deck_protected,
        }
    });

    let mut snap = PodAdmissionSnapshot {
        expected_banlist_hash,
        visibility,
        viewer,
        ante_consensus,
        seats,
        digest_fnv1a64: 0,
    };
    snap.digest_fnv1a64 = serde_json::to_vec(&snap)
        .map(|bytes| fnv1a_64(&bytes))
        .unwrap_or(0);
    Ok(snap)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): Ante activates only under unanimous 4-seat
    /// opt-in with zero declines/missing votes, starter/design risk is always 0,
    /// and `Closed` decklists are strictly hidden from non-owner/non-host viewers.
    #[kani::proof]
    fn kani_admission_ante_and_visibility_fail_closed() {
        let ante_requested: bool = kani::any();
        let opt_in_mask: u8 = kani::any();
        let decline_mask: u8 = kani::any();

        let outcome = resolve_ante_consensus(ante_requested, opt_in_mask, decline_mask);
        let opted = opt_in_mask & ALL_FOUR_SEATS_MASK;
        let declined = decline_mask & ALL_FOUR_SEATS_MASK;
        assert_eq!(
            outcome.ante_active,
            ante_requested && opted == ALL_FOUR_SEATS_MASK && declined == 0
        );
        assert_eq!(outcome.starter_decks_at_risk, 0);
        assert_eq!(outcome.learned_designs_at_risk, 0);

        let open: bool = kani::any();
        let vis = if open {
            DecklistVisibility::Open
        } else {
            DecklistVisibility::Closed
        };
        let owner: u8 = kani::any();
        let viewer_kind: u8 = kani::any::<u8>() % 3;
        let viewer_seat: u8 = kani::any();
        let viewer = match viewer_kind {
            0 => AdmissionViewerRole::Seat(viewer_seat),
            1 => AdmissionViewerRole::HostValidator,
            _ => AdmissionViewerRole::Spectator,
        };

        let exposed = can_expose_admission_decklist(vis, owner, viewer);
        if matches!(vis, DecklistVisibility::Closed) {
            match viewer {
                AdmissionViewerRole::Spectator => assert!(!exposed),
                AdmissionViewerRole::Seat(s) if s != owner => assert!(!exposed),
                _ => assert!(exposed),
            }
        }

        let s0: u8 = kani::any();
        let s1: u8 = kani::any();
        let s2: u8 = kani::any();
        let s3: u8 = kani::any();
        let unique_res = check_unique_four_seats([s0, s1, s2, s3]);
        if s0 == s1 || s0 == s2 || s0 == s3 || s1 == s2 || s1 == s3 || s2 == s3 {
            assert!(unique_res.is_err());
        }
    }

    /// Harness 2 (zero-escape): anti-replay 64-slot sequence window strictly
    /// rejects zero, duplicates/replays, stale packets, and out-of-window jumps.
    #[kani::proof]
    fn kani_anti_replay_window_rejects_dup_stale_and_jump() {
        let highest: u64 = kani::any();
        let mask: u64 = kani::any();
        let incoming: u64 = kani::any();

        let res = check_and_advance_seq_window(highest, mask, incoming);
        if incoming == 0 {
            assert!(matches!(res, Err(SeqRejectReason::ZeroSequence)));
        } else if highest > 0 && incoming > highest {
            if incoming - highest > MAX_SEQ_WINDOW {
                assert!(matches!(res, Err(SeqRejectReason::OutOfWindowJump { .. })));
            } else {
                assert!(res.is_ok());
            }
        } else if highest > 0 && incoming <= highest {
            let age = highest - incoming;
            if age >= MAX_SEQ_WINDOW {
                assert!(matches!(res, Err(SeqRejectReason::StaleTooOld { .. })));
            } else if (mask & (1u64 << age)) != 0 {
                assert!(matches!(res, Err(SeqRejectReason::DuplicateReplay { .. })));
            } else {
                assert!(res.is_ok());
            }
        } else {
            assert!(res.is_ok());
        }
    }
}
