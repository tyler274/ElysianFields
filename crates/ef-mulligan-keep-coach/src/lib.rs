//! Deterministic opening-hand mulligan keep coach and London bottom-card picker.
//!
//! Provides a `wasm32`-clean, `#![forbid(unsafe_code)]`, pure-integer engine for:
//! - Scoring 4- to 7-card opening hands (`0..=10_000` basis points) across land count,
//!   color coverage vs. spell pips, T1-T3 playability curve, ramp/acceleration,
//!   interaction/removal presence, and mulligan context (Commander free-mulligan aware)
//! - Emitting beginner-friendly verdicts (`StrongKeep`, `Keep`, `Borderline`, `Mulligan`),
//!   factor breakdowns, and concise coaching tips
//! - Deterministically selecting optimal London mulligan bottom cards with per-card
//!   rationale (protecting lands when `<= 2` remain)
//! - Lossless JSON snapshot round-trips and FNV-1a 64-bit digests

#![forbid(unsafe_code)]

pub mod coach;
pub mod commander_mulligan_odds;
pub mod digest;
pub mod error;
pub mod opening_hand_keep_score_bounds;
pub mod showcase;
pub mod types;

pub use coach::{MAX_HAND_SIZE, MAX_SCORE_BPS, MIN_HAND_SIZE, MulliganKeepCoach};
pub use commander_mulligan_odds::{
    BOTTOM_FLAG_COMBO_PIECE, BOTTOM_FLAG_INTERACTION, BOTTOM_FLAG_LAND,
    BOTTOM_FLAG_PROTECT_MIN_LANDS, BOTTOM_FLAG_RAMP, BOTTOM_FLAG_UNIQUE_FIXER,
    COMMANDER_MULLIGAN_KANI_HARNESS_COUNT, CommanderBottomPlan, CommanderDeckOddsProfile,
    CommanderOpeningHandEval, FreeMulliganTracker, MULLIGAN_BPS_SCALE, MulliganActionLabel,
    MulliganFormatPolicy, check_bottom_count_conservation, check_odds_and_combo_protection,
    compute_bottom_priority_score, evaluate_commander_opening_hand, hypergeom_at_least_bps,
    hypergeom_pmf, prob_to_bps, rule0_london_bottom_counts, select_commander_london_bottoms,
};
pub use digest::{fnv1a_64, json_digest};
pub use error::CoachError;
pub use opening_hand_keep_score_bounds::{
    ALL_LAND_SCORE_CAP_BPS, AUTO_KEEP_FLOOR_BPS, KeepOrMulligan, LONDON_MULLIGAN_CARD_VALUE_BPS,
    MAX_COLOR_FIXING_COMPONENT_BPS, MAX_LAND_RATIO_COMPONENT_BPS, MAX_MANA_CURVE_COMPONENT_BPS,
    OPENING_HAND_KEEP_BOUNDS_KANI_HARNESS_COUNT, OpeningHandProfile, OpeningHandScoreBreakdown,
    UNCASTABLE_COLOR_SCORE_CAP_BPS, ZERO_LAND_SCORE_CAP_BPS, evaluate_opening_hand_keep_score_pure,
    london_mulligan_ev_delta_bps_pure, london_mulligan_expected_next_score_bps_pure,
    opening_hand_score_digest, recommend_mulligan_action_pure, score_color_fixing_bps_pure,
    score_land_ratio_bps_pure, score_mana_curve_bps_pure,
};
pub use showcase::{
    MulliganKeepCoachShowcase, showcase_mulligan_keep_coach, showcase_mulligan_keep_coach_json,
};
pub use types::{
    BottomChoice, BottomRecommendation, CardRole, ColorMask, EarlyCurveFlags, FactorId,
    FactorScore, FormatKind, HandCard, HandContext, HandEvaluation, LandTempo, ManaColor, ManaPips,
    MulliganCoachSnapshot, MulliganVerdict, SeatRole,
};
