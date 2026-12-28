//! Privacy-safe bot decision scoring, pure-integer hypergeometric draw-odds
//! endpoints in basis points (`0..=10_000`), and bounded lookahead node budgets.
//!
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats.
//! Reuses `ef_mtg_deckbuilder::DecklistVisibility` and `ef_core::digest::fnv1a_64`.

use ef_core::digest::fnv1a_64;
use ef_mtg_deckbuilder::DecklistVisibility;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Exact basis-points denominator representing `100.00%`.
pub const BOT_BPS_SCALE: u16 = 10_000;

/// Default lookahead node budget ceiling preventing runaway bot search.
pub const DEFAULT_MAX_LOOKAHEAD_NODES: u32 = 256;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const BOT_PRIVACY_KANI_HARNESS_COUNT: usize = 2;

/// Input components used to score a candidate bot target or action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotPrivacyScoreInput {
    /// Score derived strictly from public battlefield/graveyard/stack information.
    pub public_board_score: u32,
    /// Potential score contribution from an opponent's hidden hand (always zeroed).
    pub hidden_hand_score: u32,
    /// Potential score contribution from an opponent's closed decklist.
    pub closed_decklist_score: u32,
    /// Whether decklists are globally visible under Rule-0 (`true` = `Open`).
    pub decklists_visible: bool,
}

/// Pure privacy-safe scoring function blocking omniscient cheating.
///
/// - `hidden_hand_score` is ALWAYS ignored (`0`).
/// - `closed_decklist_score` is ALWAYS ignored (`0`) when `decklists_visible == false`.
#[must_use]
pub const fn score_bot_action_privacy_safe_pure(input: BotPrivacyScoreInput) -> u32 {
    if input.decklists_visible {
        input
            .public_board_score
            .saturating_add(input.closed_decklist_score)
    } else {
        input.public_board_score
    }
}

/// Converts a canonical [`DecklistVisibility`] into whether decklists are public.
#[must_use]
pub const fn decklists_are_public(visibility: DecklistVisibility) -> bool {
    matches!(visibility, DecklistVisibility::Open)
}

/// Scored bot action receipt sealed with a deterministic digest via `ef_core::digest::fnv1a_64`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacySafeBotScoreReceipt {
    /// Effective privacy-safe score (zero hidden-info leaks).
    pub effective_score: u32,
    /// Whether hidden hand info was stripped (`always true`).
    pub hidden_hand_zeroed: bool,
    /// Whether closed decklist info was stripped.
    pub closed_decklist_zeroed: bool,
    /// Deterministic digest sealing public score and visibility state.
    pub decision_digest: String,
}

/// Evaluates a privacy-safe score and emits a deterministic sealed receipt.
#[must_use]
pub fn evaluate_privacy_safe_score(
    action_label: &str,
    visibility: DecklistVisibility,
    input: BotPrivacyScoreInput,
) -> PrivacySafeBotScoreReceipt {
    let visible = input.decklists_visible && decklists_are_public(visibility);
    let effective_score = score_bot_action_privacy_safe_pure(BotPrivacyScoreInput {
        decklists_visible: visible,
        ..input
    });
    let payload = serde_json::to_vec(&(action_label, visibility, visible, effective_score))
        .unwrap_or_default();
    let decision_digest = format!("{:016x}", fnv1a_64(&payload));
    PrivacySafeBotScoreReceipt {
        effective_score,
        hidden_hand_zeroed: true,
        closed_decklist_zeroed: !visible,
        decision_digest,
    }
}

/// Errors returned by exact hypergeometric integer calculations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DrawOddsBoundError {
    /// Population exceeds exact `u128` binomial ceiling (`100`).
    #[error("population {population} exceeds exact integer hypergeometric ceiling {max_pop}")]
    PopulationTooLarge {
        /// Requested population size.
        population: u32,
        /// Supported exact ceiling (`100`).
        max_pop: u32,
    },
    /// Intermediate `u128` binomial computation overflowed.
    #[error("hypergeometric integer overflow")]
    Overflow,
}

/// Exact integer binomial coefficient `C(n, k)` using `checked_mul` and GCD reduction.
#[must_use]
pub fn binom_checked_u128(n: u32, k: u32) -> Option<u128> {
    if k > n {
        return Some(0);
    }
    let k = k.min(n - k);
    let mut acc: u128 = 1;
    let mut i: u32 = 1;
    while i <= k {
        let num = u128::from(n - k + i);
        let den = u128::from(i);
        let g = gcd_u128(acc, den);
        let acc_reduced = acc / g;
        let den_reduced = den / g;
        let g2 = gcd_u128(num, den_reduced);
        let num_reduced = num / g2;
        acc = acc_reduced.checked_mul(num_reduced)?;
        i += 1;
    }
    Some(acc)
}

const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// Fast pure endpoint evaluator for `P(X >= required_hits)` in integer BPS (`0..=10_000`).
///
/// Handles all boundary endpoints without division or loops:
/// - `required_hits == 0` -> `Some(10_000)`
/// - `successes == 0` or `draws == 0` -> `Some(0)`
/// - `required_hits > successes` or `required_hits > draws` -> `Some(0)`
/// - `successes >= population` and `draws >= required_hits` -> `Some(10_000)`
/// - `draws >= population` and `successes >= required_hits` -> `Some(10_000)`
/// - Otherwise `None` (caller proceeds to exact binomial sum).
#[must_use]
pub const fn hypergeom_endpoint_bps_pure(
    population: u32,
    successes: u32,
    draws: u32,
    required_hits: u32,
) -> Option<u16> {
    if required_hits == 0 {
        return Some(BOT_BPS_SCALE);
    }
    if successes == 0 || draws == 0 || required_hits > successes || required_hits > draws {
        return Some(0);
    }
    if successes >= population || draws >= population {
        return Some(BOT_BPS_SCALE);
    }
    None
}

/// Computes exact pure-integer `P(X >= required_hits)` in basis points (`0..=10_000`).
///
/// Zero floating-point arithmetic; supports `population <= 100` (exact Commander decks).
pub fn hypergeom_at_least_exact_bps(
    population: u32,
    successes: u32,
    draws: u32,
    required_hits: u32,
) -> Result<u16, DrawOddsBoundError> {
    if let Some(exact) = hypergeom_endpoint_bps_pure(population, successes, draws, required_hits) {
        return Ok(exact);
    }
    if population > 100 {
        return Err(DrawOddsBoundError::PopulationTooLarge {
            population,
            max_pop: 100,
        });
    }

    let denom = binom_checked_u128(population, draws).ok_or(DrawOddsBoundError::Overflow)?;
    if denom == 0 {
        return Ok(0);
    }
    let failures = population - successes;
    let upper = successes.min(draws);
    let mut num_acc: u128 = 0;
    let mut hits = required_hits;
    while hits <= upper {
        let miss = draws - hits;
        if miss <= failures {
            let ways_hit =
                binom_checked_u128(successes, hits).ok_or(DrawOddsBoundError::Overflow)?;
            let ways_miss =
                binom_checked_u128(failures, miss).ok_or(DrawOddsBoundError::Overflow)?;
            let term = ways_hit
                .checked_mul(ways_miss)
                .ok_or(DrawOddsBoundError::Overflow)?;
            num_acc = num_acc
                .checked_add(term)
                .ok_or(DrawOddsBoundError::Overflow)?;
        }
        hits += 1;
    }

    let scaled = num_acc
        .checked_mul(u128::from(BOT_BPS_SCALE))
        .ok_or(DrawOddsBoundError::Overflow)?
        / denom;
    Ok(u16::try_from(scaled.min(u128::from(BOT_BPS_SCALE))).unwrap_or(BOT_BPS_SCALE))
}

/// Pure step check for bounded lookahead search node budgets.
#[must_use]
pub const fn step_lookahead_budget_pure(visited: u32, max_nodes: u32) -> Option<u32> {
    if visited < max_nodes {
        Some(visited + 1)
    } else {
        None
    }
}

/// Hard-capped node budget enforcing bounded bot lookahead search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookaheadBudget {
    /// Maximum allowed visited search nodes.
    pub max_nodes: u32,
    /// Nodes visited so far (`<= max_nodes`).
    pub visited_nodes: u32,
}

impl LookaheadBudget {
    /// Creates a new lookahead budget with the specified ceiling.
    #[must_use]
    pub const fn new(max_nodes: u32) -> Self {
        Self {
            max_nodes,
            visited_nodes: 0,
        }
    }

    /// Consumes one search node, returning `false` once the budget is exhausted.
    pub fn try_visit_node(&mut self) -> bool {
        if let Some(next) = step_lookahead_budget_pure(self.visited_nodes, self.max_nodes) {
            self.visited_nodes = next;
            true
        } else {
            false
        }
    }

    /// Returns `true` when no further lookahead nodes remain.
    #[must_use]
    pub const fn is_exhausted(&self) -> bool {
        self.visited_nodes >= self.max_nodes
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// when `decklists_visible == false`, neither hidden hands nor closed
    /// decklists can influence the bot's score.
    #[kani::proof]
    fn proof_hidden_scoring_zeros_private_inputs_when_decklists_hidden() {
        let public_board_score: u32 = kani::any();
        let hand_a: u32 = kani::any();
        let hand_b: u32 = kani::any();
        let deck_a: u32 = kani::any();
        let deck_b: u32 = kani::any();

        let score_a = score_bot_action_privacy_safe_pure(BotPrivacyScoreInput {
            public_board_score,
            hidden_hand_score: hand_a,
            closed_decklist_score: deck_a,
            decklists_visible: false,
        });
        let score_b = score_bot_action_privacy_safe_pure(BotPrivacyScoreInput {
            public_board_score,
            hidden_hand_score: hand_b,
            closed_decklist_score: deck_b,
            decklists_visible: false,
        });
        assert!(score_a == public_board_score);
        assert!(score_b == public_board_score);
    }

    /// Unconditional proof (zero assumption escapes):
    /// hypergeometric endpoint shortcuts return exact `0` or `10_000` BPS and
    /// bounded lookahead stepping never exceeds `max_nodes`.
    #[kani::proof]
    fn proof_draw_odds_endpoints_and_lookahead_budget_bounded() {
        let pop: u32 = kani::any();
        let succ: u32 = kani::any();
        let draws: u32 = kani::any();
        let req: u32 = kani::any();
        if let Some(bps) = hypergeom_endpoint_bps_pure(pop, succ, draws, req) {
            assert!(bps == 0 || bps == BOT_BPS_SCALE);
        }

        let visited: u32 = kani::any();
        let max_nodes: u32 = kani::any();
        match step_lookahead_budget_pure(visited, max_nodes) {
            Some(next) => {
                assert!(visited < max_nodes);
                assert!(next <= max_nodes);
            }
            None => {
                assert!(visited >= max_nodes);
            }
        }
    }
}
