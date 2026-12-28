//! Overflow-safe pure-integer `u128` hypergeometric draw-odds (`0..=10_000` bps)
//! and MTG Arena auto-pass UX banner state machine.
//!
//! Pure integer, zero floats, zero `unsafe`, zero `HashMap`/`std::time`/`rand`,
//! and `wasm32-unknown-unknown`-clean. Reuses `crate::digest::fnv1a_64`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::digest::fnv1a_64;

/// Basis-point ceiling representing `100.00%` probability.
pub const DRAW_ODDS_BPS_SCALE: u16 = 10_000;

/// Maximum library population accepted by the exact hypergeometric calculator.
pub const MAX_HYPERGEOM_POPULATION: u32 = 250;

/// Errors raised by exact hypergeometric draw-odds queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum DrawOddsError {
    #[error("population {population} outside [1, {MAX_HYPERGEOM_POPULATION}]")]
    InvalidPopulation { population: u32 },
    #[error("successes {successes} exceeds population {population}")]
    SuccessesExceedPopulation { successes: u32, population: u32 },
    #[error("draws {draws} exceeds population {population}")]
    DrawsExceedPopulation { draws: u32, population: u32 },
    #[error("binomial coefficient overflow during hypergeometric calculation")]
    Overflow,
}

/// Iterative Euclidean greatest common divisor over `u128`.
#[must_use]
pub const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Exact overflow-safe binomial coefficient `C(n, k)` using per-step GCD
/// cancellation. Returns `None` if intermediate or final results overflow `u128`.
#[must_use]
pub const fn checked_comb_u128(n: u32, k: u32) -> Option<u128> {
    if k > n {
        return Some(0);
    }
    let k_eff = if k > n - k { n - k } else { k };
    let mut acc: u128 = 1;
    let mut i: u32 = 1;
    while i <= k_eff {
        let mut num = (n - k_eff + i) as u128;
        let mut den = i as u128;
        let g1 = gcd_u128(num, den);
        num /= g1;
        den /= g1;
        let g2 = gcd_u128(acc, den);
        acc /= g2;
        den /= g2;
        let Some(next) = acc.checked_mul(num) else {
            return None;
        };
        acc = next / den;
        i += 1;
    }
    Some(acc)
}

/// Computes `floor(numer * 10_000 / denom)` without overflow using GCD reduction.
const fn ratio_to_bps_u128(numer: u128, denom: u128) -> Option<u16> {
    if denom == 0 {
        return None;
    }
    if numer == 0 {
        return Some(0);
    }
    if numer >= denom {
        return Some(DRAW_ODDS_BPS_SCALE);
    }
    let scale = DRAW_ODDS_BPS_SCALE as u128;
    let g = gcd_u128(numer, denom);
    let n_red = numer / g;
    let d_red = denom / g;
    let bps = if let Some(prod) = n_red.checked_mul(scale) {
        prod / d_red
    } else {
        let g2 = gcd_u128(scale, d_red);
        let s_red = scale / g2;
        let d2 = d_red / g2;
        if let Some(prod) = n_red.checked_mul(s_red) {
            prod / d2
        } else {
            // Exact integer floor fallback via quotient/remainder when both operands are huge.
            let q = n_red / d2;
            let r = n_red % d2;
            q.saturating_mul(s_red)
                .saturating_add(r.saturating_mul(s_red) / d2)
        }
    };
    if bps > (DRAW_ODDS_BPS_SCALE as u128) {
        Some(DRAW_ODDS_BPS_SCALE)
    } else {
        Some(bps as u16)
    }
}

fn validate_hypergeom_domain(
    population: u32,
    successes: u32,
    draws: u32,
) -> Result<(), DrawOddsError> {
    if population == 0 || population > MAX_HYPERGEOM_POPULATION {
        return Err(DrawOddsError::InvalidPopulation { population });
    }
    if successes > population {
        return Err(DrawOddsError::SuccessesExceedPopulation {
            successes,
            population,
        });
    }
    if draws > population {
        return Err(DrawOddsError::DrawsExceedPopulation { draws, population });
    }
    Ok(())
}

/// Computes exact `P(X == target_hits)` in basis points (`0..=10_000`).
///
/// # Errors
///
/// Returns [`DrawOddsError`] on invalid domain or `u128` overflow.
pub fn hypergeometric_exact_bps(
    population: u32,
    successes: u32,
    draws: u32,
    target_hits: u32,
) -> Result<u16, DrawOddsError> {
    validate_hypergeom_domain(population, successes, draws)?;
    let failures = population - successes;
    if target_hits > successes || target_hits > draws || (draws - target_hits) > failures {
        return Ok(0);
    }
    let denom = checked_comb_u128(population, draws).ok_or(DrawOddsError::Overflow)?;
    let left = checked_comb_u128(successes, target_hits).ok_or(DrawOddsError::Overflow)?;
    let right = checked_comb_u128(failures, draws - target_hits).ok_or(DrawOddsError::Overflow)?;
    let numer = left.checked_mul(right).ok_or(DrawOddsError::Overflow)?;
    ratio_to_bps_u128(numer, denom).ok_or(DrawOddsError::Overflow)
}

/// Computes exact `P(X >= min_hits)` in basis points (`0..=10_000`).
///
/// # Errors
///
/// Returns [`DrawOddsError`] on invalid domain or `u128` overflow.
pub fn hypergeometric_at_least_bps(
    population: u32,
    successes: u32,
    draws: u32,
    min_hits: u32,
) -> Result<u16, DrawOddsError> {
    validate_hypergeom_domain(population, successes, draws)?;
    if min_hits == 0 {
        return Ok(DRAW_ODDS_BPS_SCALE);
    }
    if min_hits > successes || min_hits > draws {
        return Ok(0);
    }
    let failures = population - successes;
    let guaranteed_hits = draws.saturating_sub(failures);
    if guaranteed_hits >= min_hits {
        return Ok(DRAW_ODDS_BPS_SCALE);
    }
    let denom = checked_comb_u128(population, draws).ok_or(DrawOddsError::Overflow)?;
    let lo = min_hits.max(guaranteed_hits);
    let hi = successes.min(draws);
    let mut sum_numer: u128 = 0;
    let mut hits = lo;
    while hits <= hi {
        let left = checked_comb_u128(successes, hits).ok_or(DrawOddsError::Overflow)?;
        let right = checked_comb_u128(failures, draws - hits).ok_or(DrawOddsError::Overflow)?;
        let term = left.checked_mul(right).ok_or(DrawOddsError::Overflow)?;
        sum_numer = sum_numer.checked_add(term).ok_or(DrawOddsError::Overflow)?;
        hits += 1;
    }
    ratio_to_bps_u128(sum_numer, denom).ok_or(DrawOddsError::Overflow)
}

/// MTG Arena auto-pass UX status surfaced to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPassUxStatus {
    /// Player disabled auto-pass.
    Disabled = 0,
    /// Auto-pass engaged because zero legal moves remain.
    EngagedNoMoves = 1,
    /// Auto-pass paused because the player has legal actions.
    PausedLegalAction = 2,
    /// Auto-pass paused because stack/opponent state changed with legal responses.
    PausedOpponentStackChange = 3,
    /// Auto-pass paused because Full Control is explicitly held.
    PausedFullControl = 4,
}

/// Inputs evaluated by the auto-pass UX banner state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AutoPassUxInputs {
    pub auto_pass_enabled: bool,
    pub full_control_held: bool,
    pub legal_action_count: u16,
    pub opponent_or_stack_changed: bool,
    pub turn_number: u32,
    pub priority_seq: u32,
}

/// Pure decision helper matching the strict auto-pass safety contract.
#[must_use]
pub const fn decide_auto_pass_status_pure(
    auto_pass_enabled: bool,
    full_control_held: bool,
    legal_action_count: u16,
    opponent_or_stack_changed: bool,
) -> (AutoPassUxStatus, bool) {
    if full_control_held {
        return (AutoPassUxStatus::PausedFullControl, false);
    }
    if !auto_pass_enabled {
        return (AutoPassUxStatus::Disabled, false);
    }
    if legal_action_count > 0 {
        if opponent_or_stack_changed {
            return (AutoPassUxStatus::PausedOpponentStackChange, false);
        }
        return (AutoPassUxStatus::PausedLegalAction, false);
    }
    (AutoPassUxStatus::EngagedNoMoves, true)
}

/// Rendered auto-pass UX banner descriptor with deterministic digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPassUxBanner {
    pub status: AutoPassUxStatus,
    pub should_auto_pass: bool,
    pub reason_label: String,
    pub turn_number: u32,
    pub priority_seq: u32,
    pub state_digest: u64,
}

/// Evaluates the auto-pass UX banner state machine and hashes its state via
/// `crate::digest::fnv1a_64`.
#[must_use]
pub fn evaluate_auto_pass_ux_banner(inputs: AutoPassUxInputs) -> AutoPassUxBanner {
    let (status, should_auto_pass) = decide_auto_pass_status_pure(
        inputs.auto_pass_enabled,
        inputs.full_control_held,
        inputs.legal_action_count,
        inputs.opponent_or_stack_changed,
    );
    let reason_label = match status {
        AutoPassUxStatus::Disabled => "Auto-pass disabled",
        AutoPassUxStatus::EngagedNoMoves => "No legal moves; auto-passing priority",
        AutoPassUxStatus::PausedLegalAction => "Legal actions available; awaiting player input",
        AutoPassUxStatus::PausedOpponentStackChange => {
            "Stack or opponent changed; response window open"
        }
        AutoPassUxStatus::PausedFullControl => "Full Control held; auto-pass paused",
    };

    let mut bytes = [0_u8; 10];
    bytes[0] = status as u8;
    bytes[1] = u8::from(should_auto_pass);
    bytes[2..6].copy_from_slice(&inputs.turn_number.to_le_bytes());
    bytes[6..10].copy_from_slice(&inputs.priority_seq.to_le_bytes());
    let state_digest = fnv1a_64(&bytes);

    AutoPassUxBanner {
        status,
        should_auto_pass,
        reason_label: reason_label.to_owned(),
        turn_number: inputs.turn_number,
        priority_seq: inputs.priority_seq,
        state_digest,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_autopass_ux_never_passes_with_legal_moves_or_disabled() {
        let auto_pass_enabled: bool = kani::any();
        let full_control_held: bool = kani::any();
        let legal_action_count: u16 = kani::any();
        let opponent_or_stack_changed: bool = kani::any();

        let (status, should_pass) = decide_auto_pass_status_pure(
            auto_pass_enabled,
            full_control_held,
            legal_action_count,
            opponent_or_stack_changed,
        );
        if should_pass {
            assert!(auto_pass_enabled);
            assert!(!full_control_held);
            assert_eq!(legal_action_count, 0);
            assert!(matches!(status, AutoPassUxStatus::EngagedNoMoves));
        }
        if !auto_pass_enabled || full_control_held || legal_action_count > 0 {
            assert!(!should_pass);
        }
    }

    #[kani::proof]
    fn kani_hypergeom_endpoints_exact_and_bounded() {
        let n_raw: u32 = kani::any();
        let k_raw: u32 = kani::any();
        let d_raw: u32 = kani::any();
        let n = (n_raw % 10) + 1;
        let k = k_raw % (n + 1);
        let d = d_raw % (n + 1);

        if let Some(denom) = checked_comb_u128(n, d) {
            assert!(denom >= 1);
            if let Some(bps) = ratio_to_bps_u128(0, denom) {
                assert_eq!(bps, 0);
            }
            if let Some(bps) = ratio_to_bps_u128(denom, denom) {
                assert_eq!(bps, DRAW_ODDS_BPS_SCALE);
            }
        }
        if let Some(c) = checked_comb_u128(n, k) {
            assert!(c >= 1);
        }
    }
}
