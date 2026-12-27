//! Lobby privacy masking audit, Commander Bracket `1..=5` advisory bounds,
//! and unanimous 4-seat Ante opt-in consensus gate.
//!
//! Reuses `crate::auto_pass_and_visibility::{DecklistPrivacyMode, DecklistProjectionMask, decklist_projection_mask}`
//! and `crate::room::PowerBracket` with zero duplicate enums and zero new local hash helpers.
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::auto_pass_and_visibility::{
    DecklistPrivacyMode, DecklistProjectionMask, decklist_projection_mask,
};
use crate::room::PowerBracket;

/// Canonical 4-seat Commander lobby pod size.
pub const LOBBY_AUDIT_SEAT_COUNT: usize = 4;

/// Minimum legal Commander Bracket number.
pub const MIN_COMMANDER_BRACKET: u8 = 1;

/// Maximum legal Commander Bracket number.
pub const MAX_COMMANDER_BRACKET: u8 = 5;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const LOBBY_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Maps canonical [`PowerBracket`] to numeric rank `1..=5`.
#[must_use]
pub const fn bracket_rank_pure(bracket: PowerBracket) -> u8 {
    match bracket {
        PowerBracket::Exhibition1 => 1,
        PowerBracket::Core2 => 2,
        PowerBracket::Upgraded3 => 3,
        PowerBracket::Optimized4 => 4,
        PowerBracket::Competitive5 => 5,
    }
}

/// Validates that a numeric Commander Bracket lies strictly within `1..=5`.
#[must_use]
pub const fn is_valid_bracket_number_pure(bracket: u8) -> bool {
    bracket >= MIN_COMMANDER_BRACKET && bracket <= MAX_COMMANDER_BRACKET
}

/// Pure unanimous 4-seat Ante opt-in predicate.
#[must_use]
pub const fn ante_enabled_pure(requested: bool, votes: [bool; LOBBY_AUDIT_SEAT_COUNT]) -> bool {
    requested && votes[0] && votes[1] && votes[2] && votes[3]
}

/// Seat-scoped decklist visibility projection mask delegating directly to the
/// crate's canonical [`decklist_projection_mask`] helper.
#[must_use]
pub const fn evaluate_lobby_privacy_mask_for_viewer(
    mode: DecklistPrivacyMode,
    owner_seat: u8,
    viewer_seat: Option<u8>,
    is_host_validator: bool,
) -> DecklistProjectionMask {
    let is_owner = matches!(viewer_seat, Some(seat) if seat == owner_seat);
    decklist_projection_mask(mode, is_owner || is_host_validator)
}

/// Bracket declaration for a single lobby seat (`None` for unranked decks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatBracketEntry {
    /// Seat index (`0..4`).
    pub seat_index: u8,
    /// Optional declared Commander Bracket (`1..=5`).
    pub bracket: Option<u8>,
}

/// Ante opt-in and asset-protection declaration for a single lobby seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbySeatAnteEntry {
    /// Seat index (`0..4`).
    pub seat_index: u8,
    /// Explicit seat opt-in vote for Ante wagering.
    pub ante_opt_in: bool,
}

/// Validation errors returned by lobby bracket or Ante consensus audits.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LobbyAuditError {
    /// Supplied bracket number fell outside `1..=5`.
    #[error("seat {seat_index} has invalid commander bracket {bracket} (expected 1..=5)")]
    InvalidBracket {
        /// Seat index reporting the invalid bracket (`0xff` for room target).
        seat_index: u8,
        /// Invalid numeric bracket.
        bracket: u8,
    },
    /// Seat index fell outside `0..4`.
    #[error("seat index {seat_index} is out of range for a 4-seat lobby")]
    SeatOutOfRange {
        /// Invalid seat index.
        seat_index: u8,
    },
    /// Duplicate seat index encountered across the 4 lobby entries.
    #[error("duplicate seat index {seat_index} in 4-seat lobby audit")]
    DuplicateSeat {
        /// Repeated seat index.
        seat_index: u8,
    },
}

/// Non-fatal advisory summarizing Commander Bracket spread and unranked seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BracketAdvisoryReport {
    /// Validated room target bracket (`1..=5`).
    pub target_bracket: u8,
    /// Lowest ranked bracket present among seated players, if any.
    pub min_ranked: Option<u8>,
    /// Highest ranked bracket present among seated players, if any.
    pub max_ranked: Option<u8>,
    /// Seats that did not declare a bracket (`None`).
    pub unranked_seats: Vec<u8>,
    /// Ranked seats differing from `target_bracket` by more than `1`.
    pub mismatched_seats: Vec<u8>,
    /// Spread between highest and lowest ranked brackets (`0` if fewer than 2 ranked).
    pub max_spread: u8,
}

/// Unanimous 4-seat Ante consensus outcome preserving unloseable starters and designs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyAnteConsensusReport {
    /// `true` strictly when Ante was requested AND all 4 seats opted in.
    pub ante_enabled: bool,
    /// Count of seats that explicitly opted in (`0..=4`).
    pub opted_in_count: u8,
    /// Always `true`: soulbound starter decks are never wagerable or loseable.
    pub starters_unloseable: bool,
    /// Always `true`: permanently learned GemCAD/Intaglio designs are never loseable.
    pub designs_unloseable: bool,
}

fn validate_unique_seat_indices(
    indices: [u8; LOBBY_AUDIT_SEAT_COUNT],
) -> Result<(), LobbyAuditError> {
    let mut seen_mask: u8 = 0;
    for seat_index in indices {
        if usize::from(seat_index) >= LOBBY_AUDIT_SEAT_COUNT {
            return Err(LobbyAuditError::SeatOutOfRange { seat_index });
        }
        let bit = 1u8 << seat_index;
        if (seen_mask & bit) != 0 {
            return Err(LobbyAuditError::DuplicateSeat { seat_index });
        }
        seen_mask |= bit;
    }
    Ok(())
}

/// Validates target and per-seat Commander Brackets (`1..=5`), handling unranked
/// (`None`) seats gracefully without panicking and flagging mismatches (`|diff| > 1`).
pub fn evaluate_lobby_bracket_advisory(
    target_bracket: u8,
    seats: &[SeatBracketEntry; LOBBY_AUDIT_SEAT_COUNT],
) -> Result<BracketAdvisoryReport, LobbyAuditError> {
    if !is_valid_bracket_number_pure(target_bracket) {
        return Err(LobbyAuditError::InvalidBracket {
            seat_index: u8::MAX,
            bracket: target_bracket,
        });
    }
    validate_unique_seat_indices(seats.map(|s| s.seat_index))?;

    let mut min_ranked: Option<u8> = None;
    let mut max_ranked: Option<u8> = None;
    let mut unranked_seats = Vec::new();
    let mut mismatched_seats = Vec::new();

    for seat in seats {
        match seat.bracket {
            None => unranked_seats.push(seat.seat_index),
            Some(b) => {
                if !is_valid_bracket_number_pure(b) {
                    return Err(LobbyAuditError::InvalidBracket {
                        seat_index: seat.seat_index,
                        bracket: b,
                    });
                }
                min_ranked = Some(min_ranked.map_or(b, |m| m.min(b)));
                max_ranked = Some(max_ranked.map_or(b, |m| m.max(b)));
                if b.abs_diff(target_bracket) > 1 {
                    mismatched_seats.push(seat.seat_index);
                }
            }
        }
    }

    let max_spread = match (min_ranked, max_ranked) {
        (Some(lo), Some(hi)) => hi.saturating_sub(lo),
        _ => 0,
    };

    Ok(BracketAdvisoryReport {
        target_bracket,
        min_ranked,
        max_ranked,
        unranked_seats,
        mismatched_seats,
        max_spread,
    })
}

/// Evaluates unanimous 4-seat Ante opt-in consensus, failing closed to
/// `ante_enabled = false` on any decline while guaranteeing starter decks and
/// permanent learned designs remain unloseable.
pub fn evaluate_lobby_ante_consensus(
    ante_requested: bool,
    seats: &[LobbySeatAnteEntry; LOBBY_AUDIT_SEAT_COUNT],
) -> Result<LobbyAnteConsensusReport, LobbyAuditError> {
    validate_unique_seat_indices(seats.map(|s| s.seat_index))?;
    let opted_in_count = seats[0].ante_opt_in as u8
        + seats[1].ante_opt_in as u8
        + seats[2].ante_opt_in as u8
        + seats[3].ante_opt_in as u8;
    let ante_enabled = ante_enabled_pure(
        ante_requested,
        [
            seats[0].ante_opt_in,
            seats[1].ante_opt_in,
            seats[2].ante_opt_in,
            seats[3].ante_opt_in,
        ],
    );
    Ok(LobbyAnteConsensusReport {
        ante_enabled,
        opted_in_count,
        starters_unloseable: true,
        designs_unloseable: true,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// under `HostValidationOnly`, non-owner/non-host viewers can never see
    /// decklist cards or commander names.
    #[kani::proof]
    fn proof_lobby_closed_mode_redacts_non_owner_non_host() {
        let owner_seat: u8 = kani::any();
        let has_viewer: bool = kani::any();
        let viewer_id: u8 = kani::any();
        let viewer = if has_viewer { Some(viewer_id) } else { None };
        let is_owner = matches!(viewer, Some(s) if s == owner_seat);

        let mask = evaluate_lobby_privacy_mask_for_viewer(
            DecklistPrivacyMode::HostValidationOnly,
            owner_seat,
            viewer,
            false,
        );
        if !is_owner {
            assert!(!mask.exposes_decklist_cards());
            assert!(!mask.exposes_commanders());
        } else {
            assert!(mask.exposes_decklist_cards());
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// Ante requires unanimous opt-in from all 4 seats and Bracket bounds equal `1..=5`.
    #[kani::proof]
    fn proof_ante_consensus_requires_all_four_and_brackets_bounded() {
        let req: bool = kani::any();
        let v0: bool = kani::any();
        let v1: bool = kani::any();
        let v2: bool = kani::any();
        let v3: bool = kani::any();
        let votes = [v0, v1, v2, v3];
        assert!(ante_enabled_pure(req, votes) == (req && v0 && v1 && v2 && v3));

        let bracket: u8 = kani::any();
        assert!(is_valid_bracket_number_pure(bracket) == (bracket >= 1 && bracket <= 5));
    }
}
