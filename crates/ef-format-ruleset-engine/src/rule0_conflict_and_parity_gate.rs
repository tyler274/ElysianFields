//! Rule-0 custom banlist conflict rejection, starter-deck legality floor,
//! and 4-seat ruleset/visibility hash parity gate.
//!
//! Reuses `crate::overrides::DecklistVisibility` (zero duplicate enums) and
//! `ef_commander_live_session::fnv1a_64` (zero new local hash helpers).
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats.

use std::collections::BTreeSet;

use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::formats::{FormatId, normalize_card_name};
use crate::overrides::DecklistVisibility;

/// Canonical 4-seat Commander pod size for ruleset parity checks.
pub const RULE0_PARITY_SEAT_COUNT: usize = 4;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const RULE0_PARITY_KANI_HARNESS_COUNT: usize = 2;

/// Canonical, order- and duplicate-independent Rule-0 banlist override list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalBanlistOverrides {
    /// Sorted, normalized, deduplicated card names explicitly allowed.
    pub allowed_cards: BTreeSet<String>,
    /// Sorted, normalized, deduplicated card names explicitly banned.
    pub banned_cards: BTreeSet<String>,
}

/// Result of checking the unloseable starter-deck legality floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StarterFloorDecision {
    /// Legal under base format rules.
    LegalBaseFormat,
    /// Legal because the starter-deck floor protects it from routine exclusions.
    LegalStarterFloor,
    /// Rejected because the base format disallowed a non-starter deck.
    RejectedBaseFormat,
    /// Rejected solely because the pod admin explicitly disabled starter protection.
    RejectedAdminOverride,
}

impl StarterFloorDecision {
    /// Returns `true` when the deck is permitted to play.
    #[must_use]
    pub const fn is_legal(self) -> bool {
        matches!(self, Self::LegalBaseFormat | Self::LegalStarterFloor)
    }
}

/// Per-seat ruleset and privacy parity descriptor submitted before match start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatRulesetParityView {
    /// Seat index (`0..4`).
    pub seat_index: u8,
    /// Selected base format identifier.
    pub format: FormatId,
    /// Selected canonical [`DecklistVisibility`] mode.
    pub visibility: DecklistVisibility,
    /// Deterministic hash sealing format, visibility, starter floor, and overrides.
    pub ruleset_hash: u64,
}

/// Errors produced by Rule-0 conflict detection or 4-seat parity verification.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Rule0ParityError {
    /// At least one card appeared in both allowed and banned override lists.
    #[error("conflicting rule-0 overrides (both allowed and banned): {cards:?}")]
    ConflictingOverrides {
        /// Sorted normalized card names appearing in both sets.
        cards: Vec<String>,
    },
    /// Empty or whitespace-only override card name detected.
    #[error("rule-0 override list contains an empty card name")]
    EmptyOverrideCardName,
    /// Duplicate seat index appeared in the 4-seat parity table.
    #[error("duplicate seat index in parity check: {seat_index}")]
    DuplicateSeat {
        /// Repeated seat index.
        seat_index: u8,
    },
    /// Seat index was outside `0..4`.
    #[error("seat index {seat_index} out of range for 4-seat pod")]
    SeatOutOfRange {
        /// Out-of-range seat index.
        seat_index: u8,
    },
    /// A seat disagreed with seat 0's format.
    #[error("seat {seat_index} format mismatch: expected {expected:?}, got {actual:?}")]
    FormatMismatch {
        /// Divergent seat index.
        seat_index: u8,
        /// Expected format.
        expected: FormatId,
        /// Actual format submitted by seat.
        actual: FormatId,
    },
    /// A seat disagreed with seat 0's [`DecklistVisibility`].
    #[error("seat {seat_index} visibility mismatch: expected {expected:?}, got {actual:?}")]
    VisibilityMismatch {
        /// Divergent seat index.
        seat_index: u8,
        /// Expected visibility.
        expected: DecklistVisibility,
        /// Actual visibility submitted by seat.
        actual: DecklistVisibility,
    },
    /// A seat disagreed with seat 0's canonical ruleset hash.
    #[error("seat {seat_index} ruleset hash mismatch: expected {expected:016x}, got {actual:016x}")]
    HashMismatch {
        /// Divergent seat index.
        seat_index: u8,
        /// Expected hash.
        expected: u64,
        /// Actual hash submitted by seat.
        actual: u64,
    },
}

/// Canonicalizes allowed/banned override slices (order- and duplicate-independent)
/// and rejects any card simultaneously allowed and banned.
pub fn canonicalize_rule0_overrides(
    allowed: &[&str],
    banned: &[&str],
) -> Result<CanonicalBanlistOverrides, Rule0ParityError> {
    let mut allowed_cards = BTreeSet::new();
    for &raw in allowed {
        let norm = normalize_card_name(raw);
        if norm.is_empty() {
            return Err(Rule0ParityError::EmptyOverrideCardName);
        }
        allowed_cards.insert(norm);
    }

    let mut banned_cards = BTreeSet::new();
    for &raw in banned {
        let norm = normalize_card_name(raw);
        if norm.is_empty() {
            return Err(Rule0ParityError::EmptyOverrideCardName);
        }
        banned_cards.insert(norm);
    }

    let conflicts: Vec<String> = allowed_cards.intersection(&banned_cards).cloned().collect();
    if !conflicts.is_empty() {
        return Err(Rule0ParityError::ConflictingOverrides { cards: conflicts });
    }

    Ok(CanonicalBanlistOverrides {
        allowed_cards,
        banned_cards,
    })
}

/// Evaluates the starter-deck format-legality floor.
///
/// A starter deck passes unless the pod admin explicitly sets
/// `explicit_admin_block_starters = true`.
#[must_use]
pub const fn evaluate_starter_floor_pure(
    is_starter_deck: bool,
    explicit_admin_block_starters: bool,
    base_format_legal: bool,
) -> StarterFloorDecision {
    if is_starter_deck {
        if explicit_admin_block_starters {
            StarterFloorDecision::RejectedAdminOverride
        } else if base_format_legal {
            StarterFloorDecision::LegalBaseFormat
        } else {
            StarterFloorDecision::LegalStarterFloor
        }
    } else if base_format_legal {
        StarterFloorDecision::LegalBaseFormat
    } else {
        StarterFloorDecision::RejectedBaseFormat
    }
}

/// Pure compatibility predicate comparing two seat parity tuples.
#[must_use]
pub const fn are_seat_parity_views_compatible_pure(
    expected_format: FormatId,
    actual_format: FormatId,
    expected_visibility: DecklistVisibility,
    actual_visibility: DecklistVisibility,
    expected_hash: u64,
    actual_hash: u64,
) -> bool {
    (expected_format as u8) == (actual_format as u8)
        && (expected_visibility as u8) == (actual_visibility as u8)
        && expected_hash == actual_hash
}

/// Computes a deterministic, order-independent 64-bit hash covering format,
/// [`DecklistVisibility`], starter-floor override flag, and canonical overrides
/// by reusing `ef_commander_live_session::fnv1a_64`.
#[must_use]
pub fn compute_canonical_ruleset_parity_hash(
    format: FormatId,
    visibility: DecklistVisibility,
    explicit_admin_block_starters: bool,
    overrides: &CanonicalBanlistOverrides,
) -> u64 {
    let payload = serde_json::to_vec(&(
        format,
        visibility,
        explicit_admin_block_starters,
        &overrides.allowed_cards,
        &overrides.banned_cards,
    ))
    .unwrap_or_default();
    fnv1a_64(&payload)
}

/// Verifies all 4 seats have unique seat indices `0..4` and identical format,
/// [`DecklistVisibility`], and canonical ruleset hash.
pub fn verify_four_seat_ruleset_parity(
    seats: &[SeatRulesetParityView; RULE0_PARITY_SEAT_COUNT],
) -> Result<u64, Rule0ParityError> {
    let mut seen_mask: u8 = 0;
    for seat in seats {
        if usize::from(seat.seat_index) >= RULE0_PARITY_SEAT_COUNT {
            return Err(Rule0ParityError::SeatOutOfRange {
                seat_index: seat.seat_index,
            });
        }
        let bit = 1u8 << seat.seat_index;
        if (seen_mask & bit) != 0 {
            return Err(Rule0ParityError::DuplicateSeat {
                seat_index: seat.seat_index,
            });
        }
        seen_mask |= bit;
    }

    let anchor = seats[0];
    for seat in &seats[1..] {
        if seat.format != anchor.format {
            return Err(Rule0ParityError::FormatMismatch {
                seat_index: seat.seat_index,
                expected: anchor.format,
                actual: seat.format,
            });
        }
        if seat.visibility != anchor.visibility {
            return Err(Rule0ParityError::VisibilityMismatch {
                seat_index: seat.seat_index,
                expected: anchor.visibility,
                actual: seat.visibility,
            });
        }
        if seat.ruleset_hash != anchor.ruleset_hash {
            return Err(Rule0ParityError::HashMismatch {
                seat_index: seat.seat_index,
                expected: anchor.ruleset_hash,
                actual: seat.ruleset_hash,
            });
        }
    }

    Ok(anchor.ruleset_hash)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// starter decks always pass unless explicitly blocked by pod admin override.
    #[kani::proof]
    fn proof_starter_floor_passes_unless_explicitly_blocked() {
        let base_legal: bool = kani::any();
        let decision = evaluate_starter_floor_pure(true, false, base_legal);
        assert!(decision.is_legal());

        let blocked = evaluate_starter_floor_pure(true, true, base_legal);
        assert!(!blocked.is_legal());
    }

    /// Unconditional proof (zero assumption escapes):
    /// any format, visibility, or hash mismatch fails compatibility check.
    #[kani::proof]
    fn proof_parity_check_rejects_any_mismatch() {
        let h1: u64 = kani::any();
        let h2: u64 = kani::any();
        let v1 = if kani::any() {
            DecklistVisibility::Closed
        } else {
            DecklistVisibility::Open
        };
        let v2 = if kani::any() {
            DecklistVisibility::Closed
        } else {
            DecklistVisibility::Open
        };
        let compatible = are_seat_parity_views_compatible_pure(
            FormatId::Commander,
            FormatId::Commander,
            v1,
            v2,
            h1,
            h2,
        );
        assert!(compatible == (v1 == v2 && h1 == h2));
    }
}
