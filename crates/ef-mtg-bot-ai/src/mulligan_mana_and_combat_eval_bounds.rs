//! Pure-integer competitive bot AI evaluation bounds:
//! 1. Draw-odds-weighted line selection (`0..=BOT_BPS_SCALE`).
//! 2. Lethal attack detection (life total AND 21 commander damage).
//! 3. Mana reservation for instant-speed interaction with exact conservation.
//! 4. Deterministic bounded search-depth progression (`1..=MAX_BOT_SEARCH_DEPTH`).
//!
//! Pure-Rust, zero-Bevy, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII,
//! zero new local hash helpers. Reuses
//! `crate::privacy_scoring_and_bounds::BOT_BPS_SCALE`.

use serde::{Deserialize, Serialize};

use crate::privacy_scoring_and_bounds::BOT_BPS_SCALE;

/// Hard maximum deterministic bot search depth.
pub const MAX_BOT_SEARCH_DEPTH: u8 = 6;
/// Default competitive bot search depth.
pub const DEFAULT_BOT_SEARCH_DEPTH: u8 = 3;
/// Hard ceiling on mana held up for instant-speed interaction.
pub const MAX_INTERACTION_RESERVE_MANA: u16 = 8;
/// Exact lethal single-commander damage threshold (CR 903.10a).
pub const LETHAL_COMMANDER_THRESHOLD: u32 = 21;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const BOT_EVAL_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Clamps draw-odds basis points into `0..=BOT_BPS_SCALE` (`0..=10_000`).
#[must_use]
pub const fn clamp_odds_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > BOT_BPS_SCALE {
        BOT_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Computes integer expected value scaled by clamped draw odds (`0..=10_000` bps).
///
/// Monotonically non-decreasing in `raw_odds_bps` whenever `base_value >= 0`.
#[must_use]
pub const fn score_draw_odds_line_pure(base_value: i32, raw_odds_bps: u16) -> i64 {
    let odds = clamp_odds_bps_pure(raw_odds_bps) as i64;
    (base_value as i64) * odds / (BOT_BPS_SCALE as i64)
}

/// Candidate action line evaluated by the competitive bot planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotLineCandidate {
    pub line_id: u32,
    pub base_value: i32,
    pub success_odds_bps: u16,
    pub mana_cost: u16,
    pub is_instant_interaction: bool,
}

/// Outcome selected by [`select_best_bot_line`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotLineEvalOutcome {
    pub line_id: u32,
    pub expected_value: i64,
    pub clamped_odds_bps: u16,
    pub reserved_mana_honored: bool,
}

/// Exact mana reservation plan separating interaction hold-up from main-phase mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaReservePlan {
    pub total_mana: u16,
    pub reserved_for_interaction: u16,
    pub spendable_mainphase: u16,
}

/// Reserves up to `MAX_INTERACTION_RESERVE_MANA` when instant interaction is held,
/// guaranteeing `reserved_for_interaction + spendable_mainphase == total_mana`.
#[must_use]
pub const fn compute_mana_reservation_pure(
    total_mana: u16,
    requested_reserve: u16,
    has_instant_in_hand: bool,
) -> ManaReservePlan {
    if !has_instant_in_hand {
        return ManaReservePlan {
            total_mana,
            reserved_for_interaction: 0,
            spendable_mainphase: total_mana,
        };
    }
    let capped = if requested_reserve > MAX_INTERACTION_RESERVE_MANA {
        MAX_INTERACTION_RESERVE_MANA
    } else {
        requested_reserve
    };
    let reserved = if capped > total_mana {
        total_mana
    } else {
        capped
    };
    ManaReservePlan {
        total_mana,
        reserved_for_interaction: reserved,
        spendable_mainphase: total_mana - reserved,
    }
}

/// Selects the highest expected-value affordable bot line, honoring mana
/// reservation for sorcery-speed lines and breaking ties by lowest `line_id`.
#[must_use]
pub fn select_best_bot_line(
    candidates: &[BotLineCandidate],
    available_mana: u16,
    requested_reserve: u16,
    has_instant_in_hand: bool,
) -> Option<BotLineEvalOutcome> {
    let plan =
        compute_mana_reservation_pure(available_mana, requested_reserve, has_instant_in_hand);
    let mut best: Option<BotLineEvalOutcome> = None;

    for cand in candidates {
        let budget = if cand.is_instant_interaction {
            plan.total_mana
        } else {
            plan.spendable_mainphase
        };
        if cand.mana_cost > budget {
            continue;
        }
        let clamped_odds_bps = clamp_odds_bps_pure(cand.success_odds_bps);
        let expected_value = score_draw_odds_line_pure(cand.base_value, clamped_odds_bps);
        let outcome = BotLineEvalOutcome {
            line_id: cand.line_id,
            expected_value,
            clamped_odds_bps,
            reserved_mana_honored: !cand.is_instant_interaction
                || cand.mana_cost <= plan.total_mana,
        };
        match best {
            None => best = Some(outcome),
            Some(prev)
                if outcome.expected_value > prev.expected_value
                    || (outcome.expected_value == prev.expected_value
                        && outcome.line_id < prev.line_id) =>
            {
                best = Some(outcome);
            }
            Some(_) => {}
        }
    }
    best
}

/// Lethal combat attack evaluation across normal life and commander damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LethalAttackVerdict {
    pub total_unblocked_power: u32,
    pub projected_commander_damage: u32,
    pub life_lethal: bool,
    pub commander_lethal: bool,
    pub any_lethal: bool,
}

/// Checks whether unblocked combat damage kills via life total or 21 commander damage.
#[must_use]
pub const fn detect_lethal_attack_pure(
    unblocked_power: u32,
    defender_life: u32,
    commander_unblocked_power: u32,
    prior_commander_damage: u32,
) -> LethalAttackVerdict {
    let life_lethal = unblocked_power >= defender_life;
    let projected_commander_damage =
        prior_commander_damage.saturating_add(commander_unblocked_power);
    let commander_lethal = projected_commander_damage >= LETHAL_COMMANDER_THRESHOLD;
    LethalAttackVerdict {
        total_unblocked_power: unblocked_power,
        projected_commander_damage,
        life_lethal,
        commander_lethal,
        any_lethal: life_lethal || commander_lethal,
    }
}

/// Clamps bot lookahead depth into `1..=MAX_BOT_SEARCH_DEPTH`.
#[must_use]
pub const fn clamp_search_depth_pure(raw_depth: u8) -> u8 {
    if raw_depth == 0 {
        1
    } else if raw_depth > MAX_BOT_SEARCH_DEPTH {
        MAX_BOT_SEARCH_DEPTH
    } else {
        raw_depth
    }
}

/// Advances search depth by 1 strictly while below the clamped depth cap.
#[must_use]
pub const fn step_search_depth_pure(current_depth: u8, raw_max_depth: u8) -> Option<u8> {
    let cap = clamp_search_depth_pure(raw_max_depth);
    if current_depth < cap {
        Some(current_depth + 1)
    } else {
        None
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves exact mana reservation conservation and bounded deterministic
    /// search depth progression across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_mana_reservation_and_search_depth_bounds() {
        let total_mana: u16 = kani::any();
        let requested_reserve: u16 = kani::any();
        let has_instant: bool = kani::any();
        let plan = compute_mana_reservation_pure(total_mana, requested_reserve, has_instant);

        assert!(plan.reserved_for_interaction <= total_mana);
        assert!(plan.reserved_for_interaction <= MAX_INTERACTION_RESERVE_MANA);
        assert!(plan.reserved_for_interaction + plan.spendable_mainphase == total_mana);
        if !has_instant {
            assert!(plan.reserved_for_interaction == 0);
        }

        let current_depth: u8 = kani::any();
        let raw_max_depth: u8 = kani::any();
        let cap = clamp_search_depth_pure(raw_max_depth);
        assert!(cap >= 1 && cap <= MAX_BOT_SEARCH_DEPTH);
        if let Some(next) = step_search_depth_pure(current_depth, raw_max_depth) {
            assert!(next <= MAX_BOT_SEARCH_DEPTH);
            assert!(next == current_depth + 1);
        }
    }

    /// Proves exact lethal attack detection (life + 21 commander damage) and
    /// draw-odds line scoring monotonicity across all symbolic inputs with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_lethal_detection_and_draw_odds_monotonicity() {
        let unblocked: u32 = kani::any();
        let defender_life: u32 = kani::any();
        let cmdr_power: u32 = kani::any();
        let prior_cmdr: u32 = kani::any();
        let verdict = detect_lethal_attack_pure(unblocked, defender_life, cmdr_power, prior_cmdr);

        assert!(verdict.life_lethal == (unblocked >= defender_life));
        assert!(
            verdict.commander_lethal
                == (prior_cmdr.saturating_add(cmdr_power) >= LETHAL_COMMANDER_THRESHOLD)
        );
        assert!(verdict.any_lethal == (verdict.life_lethal || verdict.commander_lethal));

        let base_val: i32 = kani::any();
        let odds_a: u16 = kani::any();
        let odds_b: u16 = kani::any();
        if base_val >= 0 && clamp_odds_bps_pure(odds_a) <= clamp_odds_bps_pure(odds_b) {
            assert!(
                score_draw_odds_line_pure(base_val, odds_a)
                    <= score_draw_odds_line_pure(base_val, odds_b)
            );
        }
    }
}
