//! Pure-integer opening-hand keep score (`0..=10_000` bps) evaluator across
//! land ratio, 5-bit WUBRG color fixing, and mana curve, plus bounded London
//! mulligan expected-value delta recommendations.
//!
//! Reuses [`MAX_SCORE_BPS`] and [`fnv1a_64`]. Zero Bevy, zero floats, zero
//! unordered maps, zero wall-clock calls, zero RNG, and
//! `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};

use crate::coach::MAX_SCORE_BPS;
use crate::digest::fnv1a_64;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const OPENING_HAND_KEEP_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Maximum land-ratio component score in basis points.
pub const MAX_LAND_RATIO_COMPONENT_BPS: u32 = 4_000;

/// Maximum color-fixing component score in basis points.
pub const MAX_COLOR_FIXING_COMPONENT_BPS: u32 = 3_000;

/// Maximum mana-curve component score in basis points.
pub const MAX_MANA_CURVE_COMPONENT_BPS: u32 = 3_000;

/// Sanity cap applied to zero-land opening hands.
pub const ZERO_LAND_SCORE_CAP_BPS: u32 = 2_400;

/// Sanity cap applied to all-land opening hands (`hand_size >= 2`).
pub const ALL_LAND_SCORE_CAP_BPS: u32 = 2_600;

/// Sanity cap applied when required colors have zero overlap with available sources.
pub const UNCASTABLE_COLOR_SCORE_CAP_BPS: u32 = 4_200;

/// Expected score penalty per non-free London mulligan bottomed card (bps).
pub const LONDON_MULLIGAN_CARD_VALUE_BPS: u32 = 850;

/// Minimum strong-keep threshold bypassing marginal mulligan suggestions.
pub const AUTO_KEEP_FLOOR_BPS: u32 = 8_000;

/// 5-bit WUBRG color bitmask filter.
const WUBRG_MASK: u8 = 0x1F;

/// Pure-integer helper for `const fn` minimum.
const fn min_u32(a: u32, b: u32) -> u32 {
    if a < b { a } else { b }
}

/// Binary recommendation emitted by [`recommend_mulligan_action_pure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeepOrMulligan {
    /// Keep the current opening hand.
    Keep,
    /// Take a London mulligan for higher expected value.
    Mulligan,
}

/// Compact pure-integer summary of an opening hand for keep-score evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningHandProfile {
    /// Opening hand card count (`0..=7`).
    pub hand_size: u8,
    /// Number of land cards in hand.
    pub land_count: u8,
    /// 5-bit WUBRG color mask required by spells in hand.
    pub colors_needed_mask: u8,
    /// 5-bit WUBRG color mask produced by lands/mana in hand.
    pub colors_available_mask: u8,
    /// Castable mana-value 1 or 2 plays in hand.
    pub early_plays_mv1_to_2: u8,
    /// Mana-value 3 plays in hand.
    pub mid_plays_mv3: u8,
    /// Expensive clunk spells (mana value 5+).
    pub high_mv_clunk: u8,
    /// Count of multi-color fixing lands/rocks in hand.
    pub fixing_sources: u8,
}

/// Component breakdown of an opening hand's keep score (`0..=10_000` bps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningHandScoreBreakdown {
    /// Land-ratio score (`0..=4_000` bps).
    pub land_ratio_bps: u32,
    /// Color-fixing score (`0..=3_000` bps).
    pub color_fixing_bps: u32,
    /// Mana-curve score (`0..=3_000` bps).
    pub mana_curve_bps: u32,
    /// Capped total keep score (`0..=10_000` bps).
    pub total_keep_score_bps: u32,
    /// Whether a zero-land, all-land, or uncastable-color cap was enforced.
    pub sanity_cap_applied: bool,
}

/// Scores land-count balance for an opening hand (`0..=4_000` bps).
#[must_use]
pub const fn score_land_ratio_bps_pure(hand_size: u8, land_count: u8) -> u32 {
    if hand_size == 0 || land_count == 0 {
        return 0;
    }
    if hand_size >= 2 && land_count >= hand_size {
        return 0;
    }
    let ideal_min = if hand_size >= 6 { 2 } else { 1 };
    let ideal_max = if hand_size >= 6 {
        3
    } else if hand_size >= 4 {
        2
    } else {
        1
    };
    if land_count >= ideal_min && land_count <= ideal_max {
        MAX_LAND_RATIO_COMPONENT_BPS
    } else {
        let dist = if land_count < ideal_min {
            ideal_min - land_count
        } else {
            land_count - ideal_max
        };
        let penalty = (dist as u32).saturating_mul(1_100);
        MAX_LAND_RATIO_COMPONENT_BPS.saturating_sub(penalty)
    }
}

/// Scores 5-bit WUBRG color coverage plus fixing bonus (`0..=3_000` bps).
#[must_use]
pub const fn score_color_fixing_bps_pure(
    colors_needed_mask: u8,
    colors_available_mask: u8,
    fixing_sources: u8,
) -> u32 {
    let needed = colors_needed_mask & WUBRG_MASK;
    let available = colors_available_mask & WUBRG_MASK;
    let needed_count = needed.count_ones();
    let covered = (needed & available).count_ones();
    let coverage_bps = match covered.saturating_mul(2_400).checked_div(needed_count) {
        Some(ratio) => ratio,
        None => 2_400,
    };
    let capped_fixers = if fixing_sources > 3 {
        3
    } else {
        fixing_sources
    };
    let fixer_bonus = (capped_fixers as u32).saturating_mul(200);
    min_u32(
        coverage_bps.saturating_add(fixer_bonus),
        MAX_COLOR_FIXING_COMPONENT_BPS,
    )
}

/// Scores early/mid curve playability minus high-MV clunk (`0..=3_000` bps).
#[must_use]
pub const fn score_mana_curve_bps_pure(
    early_plays_mv1_to_2: u8,
    mid_plays_mv3: u8,
    high_mv_clunk: u8,
    land_count: u8,
) -> u32 {
    if land_count == 0 {
        return 0;
    }
    let early = if early_plays_mv1_to_2 > 2 {
        2
    } else {
        early_plays_mv1_to_2
    };
    let mid = if mid_plays_mv3 > 2 { 2 } else { mid_plays_mv3 };
    let clunk = if high_mv_clunk > 4 { 4 } else { high_mv_clunk };
    let base = (early as u32)
        .saturating_mul(1_000)
        .saturating_add((mid as u32).saturating_mul(500));
    let penalty = (clunk as u32).saturating_mul(450);
    min_u32(base.saturating_sub(penalty), MAX_MANA_CURVE_COMPONENT_BPS)
}

/// Evaluates an opening hand into bounded basis-point components and total score.
#[must_use]
pub const fn evaluate_opening_hand_keep_score_pure(
    profile: OpeningHandProfile,
) -> OpeningHandScoreBreakdown {
    let land_ratio_bps = score_land_ratio_bps_pure(profile.hand_size, profile.land_count);
    let color_fixing_bps = score_color_fixing_bps_pure(
        profile.colors_needed_mask,
        profile.colors_available_mask,
        profile.fixing_sources,
    );
    let mana_curve_bps = score_mana_curve_bps_pure(
        profile.early_plays_mv1_to_2,
        profile.mid_plays_mv3,
        profile.high_mv_clunk,
        profile.land_count,
    );
    let mut total = min_u32(
        land_ratio_bps
            .saturating_add(color_fixing_bps)
            .saturating_add(mana_curve_bps),
        MAX_SCORE_BPS,
    );
    let mut sanity_cap_applied = false;

    let needed = profile.colors_needed_mask & WUBRG_MASK;
    let available = profile.colors_available_mask & WUBRG_MASK;
    let zero_color_overlap = needed != 0 && (needed & available) == 0;

    if profile.land_count == 0 {
        if total > ZERO_LAND_SCORE_CAP_BPS {
            total = ZERO_LAND_SCORE_CAP_BPS;
            sanity_cap_applied = true;
        }
    } else if profile.hand_size >= 2 && profile.land_count >= profile.hand_size {
        if total > ALL_LAND_SCORE_CAP_BPS {
            total = ALL_LAND_SCORE_CAP_BPS;
            sanity_cap_applied = true;
        }
    } else if zero_color_overlap && total > UNCASTABLE_COLOR_SCORE_CAP_BPS {
        total = UNCASTABLE_COLOR_SCORE_CAP_BPS;
        sanity_cap_applied = true;
    }

    OpeningHandScoreBreakdown {
        land_ratio_bps,
        color_fixing_bps,
        mana_curve_bps,
        total_keep_score_bps: total,
        sanity_cap_applied,
    }
}

/// Expected keep score of the next London mulligan hand (`0..=10_000` bps).
#[must_use]
pub const fn london_mulligan_expected_next_score_bps_pure(
    deck_baseline_bps: u32,
    next_mulligan_index: u8,
    free_mulligans_remaining: u8,
) -> u32 {
    let baseline = min_u32(deck_baseline_bps, MAX_SCORE_BPS);
    if free_mulligans_remaining > 0 {
        return baseline;
    }
    let steps = if next_mulligan_index > 7 {
        7
    } else {
        next_mulligan_index
    };
    let penalty = (steps as u32).saturating_mul(LONDON_MULLIGAN_CARD_VALUE_BPS);
    baseline.saturating_sub(penalty)
}

/// Signed expected-value delta (`next_expected - current_keep`) in `[-10_000, 10_000]` bps.
///
/// Positive values mean mulliganing improves expected value over keeping.
#[must_use]
pub const fn london_mulligan_ev_delta_bps_pure(
    current_keep_bps: u32,
    deck_baseline_bps: u32,
    next_mulligan_index: u8,
    free_mulligans_remaining: u8,
) -> i32 {
    let current = min_u32(current_keep_bps, MAX_SCORE_BPS) as i32;
    let next_expected = london_mulligan_expected_next_score_bps_pure(
        deck_baseline_bps,
        next_mulligan_index,
        free_mulligans_remaining,
    ) as i32;
    next_expected - current
}

/// Converts keep score and mulligan EV delta into a deterministic recommendation.
#[must_use]
pub const fn recommend_mulligan_action_pure(
    ev_delta_bps: i32,
    current_keep_bps: u32,
) -> KeepOrMulligan {
    if current_keep_bps >= AUTO_KEEP_FLOOR_BPS || ev_delta_bps <= 0 {
        KeepOrMulligan::Keep
    } else {
        KeepOrMulligan::Mulligan
    }
}

/// Deterministic 64-bit FNV-1a digest over a keep-score breakdown and EV delta.
#[must_use]
pub fn opening_hand_score_digest(breakdown: OpeningHandScoreBreakdown, ev_delta_bps: i32) -> u64 {
    let mut buf = [0_u8; 21];
    buf[0..4].copy_from_slice(&breakdown.land_ratio_bps.to_le_bytes());
    buf[4..8].copy_from_slice(&breakdown.color_fixing_bps.to_le_bytes());
    buf[8..12].copy_from_slice(&breakdown.mana_curve_bps.to_le_bytes());
    buf[12..16].copy_from_slice(&breakdown.total_keep_score_bps.to_le_bytes());
    buf[16..20].copy_from_slice(&ev_delta_bps.to_le_bytes());
    buf[20] = u8::from(breakdown.sanity_cap_applied);
    fnv1a_64(&buf)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_keep_score_bounded_and_structural_caps_hold() {
        let profile = OpeningHandProfile {
            hand_size: kani::any::<u8>(),
            land_count: kani::any::<u8>(),
            colors_needed_mask: kani::any::<u8>(),
            colors_available_mask: kani::any::<u8>(),
            early_plays_mv1_to_2: kani::any::<u8>(),
            mid_plays_mv3: kani::any::<u8>(),
            high_mv_clunk: kani::any::<u8>(),
            fixing_sources: kani::any::<u8>(),
        };
        let breakdown = evaluate_opening_hand_keep_score_pure(profile);
        assert!(breakdown.land_ratio_bps <= MAX_LAND_RATIO_COMPONENT_BPS);
        assert!(breakdown.color_fixing_bps <= MAX_COLOR_FIXING_COMPONENT_BPS);
        assert!(breakdown.mana_curve_bps <= MAX_MANA_CURVE_COMPONENT_BPS);
        assert!(breakdown.total_keep_score_bps <= MAX_SCORE_BPS);

        if profile.land_count == 0 {
            assert!(breakdown.total_keep_score_bps <= ZERO_LAND_SCORE_CAP_BPS);
        } else if profile.hand_size >= 2 && profile.land_count >= profile.hand_size {
            assert!(breakdown.total_keep_score_bps <= ALL_LAND_SCORE_CAP_BPS);
        }
    }

    #[kani::proof]
    fn prove_london_mulligan_ev_delta_bounded_and_free_dominates() {
        let current_keep_bps = kani::any::<u32>();
        let deck_baseline_bps = kani::any::<u32>();
        let next_mulligan_index = kani::any::<u8>();
        let free_rem = kani::any::<u8>();

        let next_score = london_mulligan_expected_next_score_bps_pure(
            deck_baseline_bps,
            next_mulligan_index,
            free_rem,
        );
        assert!(next_score <= MAX_SCORE_BPS);

        let delta = london_mulligan_ev_delta_bps_pure(
            current_keep_bps,
            deck_baseline_bps,
            next_mulligan_index,
            free_rem,
        );
        assert!(delta >= -(MAX_SCORE_BPS as i32));
        assert!(delta <= MAX_SCORE_BPS as i32);

        let delta_free = london_mulligan_ev_delta_bps_pure(
            current_keep_bps,
            deck_baseline_bps,
            next_mulligan_index,
            1,
        );
        let delta_paid = london_mulligan_ev_delta_bps_pure(
            current_keep_bps,
            deck_baseline_bps,
            next_mulligan_index,
            0,
        );
        assert!(delta_free >= delta_paid);
    }
}
