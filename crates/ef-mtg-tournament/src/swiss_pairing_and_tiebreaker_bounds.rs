//! Pure-integer Swiss tournament pairing without repeat opponents, bye
//! conservation (at most 1 bye per odd round, never twice to the same player),
//! and official 33% floor (`3_300..=10_000` bps) OMW%/GW% tiebreakers.
//!
//! Pure-Rust, zero-Bevy, pure integer, `wasm32`-clean, zero floats, zero
//! unordered maps/time/PRNG, pure ASCII, zero new local hash helpers.
//! Reuses `crate::commander_swiss_and_ante_gate::{SWISS_BPS_SCALE, SWISS_OMW_FLOOR_BPS}`.

#![forbid(unsafe_code)]

use std::cmp::Reverse;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander_swiss_and_ante_gate::{SWISS_BPS_SCALE, SWISS_OMW_FLOOR_BPS};

/// Official 33.00% tiebreaker floor in basis points (`3_300`).
pub const TIEBREAKER_FLOOR_BPS: u16 = SWISS_OMW_FLOOR_BPS;
/// Maximum tiebreaker value in basis points (`10_000`).
pub const TIEBREAKER_CEIL_BPS: u16 = SWISS_BPS_SCALE;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const SWISS_PAIRING_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by Swiss pairing, bye conservation, or verification checks.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SwissPairingBoundsError {
    #[error("duplicate entrant player id {player_id}")]
    DuplicateEntrant { player_id: u32 },
    #[error("no repeat-free Swiss pairing available for {player_count} entrants")]
    NoRepeatFreePairingAvailable { player_count: usize },
    #[error("no eligible player available for odd-round bye")]
    NoEligibleByePlayer,
    #[error("player {player_id} cannot receive a second bye")]
    ByeAlreadyAssigned { player_id: u32 },
    #[error("unexpected bye count {got} for player count {player_count} (expected {expected})")]
    InvalidByeCount {
        got: usize,
        expected: usize,
        player_count: usize,
    },
    #[error("repeat opponent pairing detected between {a} and {b}")]
    RepeatOpponentPaired { a: u32, b: u32 },
    #[error("pairing references unknown or duplicate player id {player_id}")]
    InvalidPairingParticipant { player_id: u32 },
}

/// Entrant record used to construct and validate one repeat-free Swiss round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissEntrantRecord {
    pub player_id: u32,
    pub match_points: u32,
    pub received_bye: bool,
    pub prior_opponents: BTreeSet<u32>,
}

/// One two-player Swiss pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissPairingMatch {
    pub player_a: u32,
    pub player_b: u32,
}

/// Planned pairings and optional odd-round bye for one Swiss round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwissRoundPlan {
    pub pairings: Vec<SwissPairingMatch>,
    pub bye_player: Option<u32>,
}

/// Returns the exact required bye count (`0` for even fields, `1` for odd fields).
#[must_use]
pub const fn expected_bye_count_pure(player_count: usize) -> usize {
    player_count % 2
}

/// Returns `true` iff a player may legally receive a bye in the current round.
#[must_use]
pub const fn can_assign_bye_pure(
    already_received_bye: bool,
    round_byes_assigned: usize,
    player_count: usize,
) -> bool {
    !already_received_bye && round_byes_assigned < expected_bye_count_pure(player_count)
}

/// Bitmask repeat-opponent check over bounded slot index `0..64`.
#[must_use]
pub const fn is_repeat_pair_pure(prior_opponent_mask: u64, candidate_slot: u8) -> bool {
    if candidate_slot >= 64 {
        return false;
    }
    (prior_opponent_mask & (1u64 << candidate_slot)) != 0
}

/// Clamps any raw basis-point tiebreaker into the official `3_300..=10_000` range.
#[must_use]
pub const fn clamp_tiebreaker_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps < TIEBREAKER_FLOOR_BPS {
        TIEBREAKER_FLOOR_BPS
    } else if raw_bps > TIEBREAKER_CEIL_BPS {
        TIEBREAKER_CEIL_BPS
    } else {
        raw_bps
    }
}

/// Computes integer match/game win percentage in basis points clamped to `3_300..=10_000`.
#[must_use]
pub const fn win_percentage_bps_clamped_pure(points_earned: u32, max_points_possible: u32) -> u16 {
    if max_points_possible == 0 {
        return TIEBREAKER_FLOOR_BPS;
    }
    let scaled = (points_earned as u64).saturating_mul(TIEBREAKER_CEIL_BPS as u64);
    let raw = scaled / (max_points_possible as u64);
    if raw > TIEBREAKER_CEIL_BPS as u64 {
        TIEBREAKER_CEIL_BPS
    } else {
        clamp_tiebreaker_bps_pure(raw as u16)
    }
}

/// Computes average opponent tiebreaker (OMW% or OGW%) clamped to `3_300..=10_000`.
#[must_use]
pub fn average_opponent_tiebreaker_bps(opponent_win_bps: &[u16]) -> u16 {
    if opponent_win_bps.is_empty() {
        return TIEBREAKER_FLOOR_BPS;
    }
    let mut sum = 0u64;
    for &opp in opponent_win_bps {
        sum = sum.saturating_add(u64::from(clamp_tiebreaker_bps_pure(opp)));
    }
    let avg = sum / (opponent_win_bps.len() as u64);
    if avg > u64::from(TIEBREAKER_CEIL_BPS) {
        TIEBREAKER_CEIL_BPS
    } else {
        clamp_tiebreaker_bps_pure(avg as u16)
    }
}

/// Pure two-opponent OMW% average helper used by formal Kani harnesses.
#[must_use]
pub const fn average_two_opponents_bps_pure(opp_a_bps: u16, opp_b_bps: u16) -> u16 {
    let a = clamp_tiebreaker_bps_pure(opp_a_bps) as u32;
    let b = clamp_tiebreaker_bps_pure(opp_b_bps) as u32;
    clamp_tiebreaker_bps_pure(((a + b) / 2) as u16)
}

/// Maximum recursive nodes explored by repeat-free Swiss backtracking.
const MAX_PAIRING_BACKTRACK_NODES: usize = 4_096;

fn backtrack_pair(
    ordered: &[&SwissEntrantRecord],
    used: &mut [bool],
    remaining_nodes: &mut usize,
    out: &mut Vec<SwissPairingMatch>,
) -> bool {
    if *remaining_nodes == 0 {
        return false;
    }
    *remaining_nodes -= 1;
    let Some(first) = used.iter().position(|&flag| !flag) else {
        return true;
    };
    used[first] = true;
    let a = ordered[first];
    for second in (first + 1)..ordered.len() {
        if used[second] {
            continue;
        }
        let b = ordered[second];
        if a.prior_opponents.contains(&b.player_id) || b.prior_opponents.contains(&a.player_id) {
            continue;
        }
        used[second] = true;
        out.push(SwissPairingMatch {
            player_a: a.player_id,
            player_b: b.player_id,
        });
        if backtrack_pair(ordered, used, remaining_nodes, out) {
            return true;
        }
        let _ = out.pop();
        used[second] = false;
    }
    used[first] = false;
    false
}

/// Pairs one Swiss round without repeat opponents and assigns at most one
/// non-repeating bye when the field size is odd.
pub fn pair_swiss_round_no_repeats(
    entrants: &[SwissEntrantRecord],
) -> Result<SwissRoundPlan, SwissPairingBoundsError> {
    let mut seen_ids = BTreeSet::new();
    for e in entrants {
        if !seen_ids.insert(e.player_id) {
            return Err(SwissPairingBoundsError::DuplicateEntrant {
                player_id: e.player_id,
            });
        }
    }

    let mut ranked: Vec<&SwissEntrantRecord> = entrants.iter().collect();
    ranked.sort_by_key(|e| (Reverse(e.match_points), e.player_id));

    let needs_bye = expected_bye_count_pure(ranked.len()) == 1;
    let mut bye_player = None;
    if needs_bye {
        // Assign the bye to the lowest-ranked eligible entrant without a prior bye.
        let mut chosen_idx = None;
        for (idx, ent) in ranked.iter().enumerate().rev() {
            if !ent.received_bye {
                chosen_idx = Some(idx);
                break;
            }
        }
        let Some(idx) = chosen_idx else {
            return Err(SwissPairingBoundsError::NoEligibleByePlayer);
        };
        let ent = ranked.remove(idx);
        bye_player = Some(ent.player_id);
    }

    let mut used = vec![false; ranked.len()];
    let mut pairings = Vec::with_capacity(ranked.len() / 2);
    let mut remaining_nodes = MAX_PAIRING_BACKTRACK_NODES;
    if !backtrack_pair(&ranked, &mut used, &mut remaining_nodes, &mut pairings) {
        return Err(SwissPairingBoundsError::NoRepeatFreePairingAvailable {
            player_count: entrants.len(),
        });
    }

    let plan = SwissRoundPlan {
        pairings,
        bye_player,
    };
    verify_swiss_round_plan(entrants, &plan)?;
    Ok(plan)
}

/// Verifies exact participant coverage, bye uniqueness, and zero repeat opponents.
pub fn verify_swiss_round_plan(
    entrants: &[SwissEntrantRecord],
    plan: &SwissRoundPlan,
) -> Result<(), SwissPairingBoundsError> {
    let mut by_id = std::collections::BTreeMap::new();
    for e in entrants {
        if by_id.insert(e.player_id, e).is_some() {
            return Err(SwissPairingBoundsError::DuplicateEntrant {
                player_id: e.player_id,
            });
        }
    }

    let expected_byes = expected_bye_count_pure(entrants.len());
    let actual_byes = usize::from(plan.bye_player.is_some());
    if actual_byes != expected_byes {
        return Err(SwissPairingBoundsError::InvalidByeCount {
            got: actual_byes,
            expected: expected_byes,
            player_count: entrants.len(),
        });
    }

    let mut covered = BTreeSet::new();
    if let Some(bye_id) = plan.bye_player {
        let Some(ent) = by_id.get(&bye_id) else {
            return Err(SwissPairingBoundsError::InvalidPairingParticipant { player_id: bye_id });
        };
        if ent.received_bye {
            return Err(SwissPairingBoundsError::ByeAlreadyAssigned { player_id: bye_id });
        }
        let _ = covered.insert(bye_id);
    }

    for pair in &plan.pairings {
        let Some(ent_a) = by_id.get(&pair.player_a) else {
            return Err(SwissPairingBoundsError::InvalidPairingParticipant {
                player_id: pair.player_a,
            });
        };
        let Some(ent_b) = by_id.get(&pair.player_b) else {
            return Err(SwissPairingBoundsError::InvalidPairingParticipant {
                player_id: pair.player_b,
            });
        };
        if pair.player_a == pair.player_b
            || !covered.insert(pair.player_a)
            || !covered.insert(pair.player_b)
        {
            return Err(SwissPairingBoundsError::InvalidPairingParticipant {
                player_id: pair.player_a,
            });
        }
        if ent_a.prior_opponents.contains(&pair.player_b)
            || ent_b.prior_opponents.contains(&pair.player_a)
        {
            return Err(SwissPairingBoundsError::RepeatOpponentPaired {
                a: pair.player_a,
                b: pair.player_b,
            });
        }
    }

    if covered.len() != entrants.len() {
        return Err(SwissPairingBoundsError::InvalidPairingParticipant { player_id: 0 });
    }
    Ok(())
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves official 33% tiebreaker floor (`3_300..=10_000` bps) and exact
    /// odd-round bye conservation across all symbolic inputs with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_tiebreaker_33pct_floor_and_bye_conservation() {
        let raw_bps: u16 = kani::any();
        let clamped = clamp_tiebreaker_bps_pure(raw_bps);
        assert!(clamped >= TIEBREAKER_FLOOR_BPS && clamped <= TIEBREAKER_CEIL_BPS);

        let points: u32 = kani::any();
        let max_points: u32 = kani::any();
        let wp = win_percentage_bps_clamped_pure(points, max_points);
        assert!(wp >= TIEBREAKER_FLOOR_BPS && wp <= TIEBREAKER_CEIL_BPS);

        let player_count: usize = kani::any();
        let already_bye: bool = kani::any();
        let round_byes: usize = kani::any();
        let expected = expected_bye_count_pure(player_count);
        assert!(expected <= 1);
        assert!(expected == (player_count % 2));

        let allowed = can_assign_bye_pure(already_bye, round_byes, player_count);
        if already_bye || round_byes >= 1 || player_count % 2 == 0 {
            assert!(!allowed);
        } else {
            assert!(allowed);
        }
    }

    /// Proves bitmask repeat-opponent detection and bounded/monotone two-opponent
    /// OMW% averaging across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_repeat_pair_guard_and_omw_bounds() {
        let prior_mask: u64 = kani::any();
        let slot: u8 = kani::any();
        let repeated = is_repeat_pair_pure(prior_mask, slot);
        if slot >= 64 {
            assert!(!repeated);
        } else {
            assert!(repeated == ((prior_mask & (1u64 << slot)) != 0));
        }

        let opp_a: u16 = kani::any();
        let opp_b: u16 = kani::any();
        let avg = average_two_opponents_bps_pure(opp_a, opp_b);
        assert!(avg >= TIEBREAKER_FLOOR_BPS && avg <= TIEBREAKER_CEIL_BPS);

        let opp_a_hi: u16 = kani::any();
        if clamp_tiebreaker_bps_pure(opp_a) <= clamp_tiebreaker_bps_pure(opp_a_hi) {
            let avg_hi = average_two_opponents_bps_pure(opp_a_hi, opp_b);
            assert!(avg <= avg_hi);
        }
    }
}
