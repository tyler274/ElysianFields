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
pub mod digest;
pub mod error;
pub mod showcase;
pub mod types;

pub use coach::{MAX_HAND_SIZE, MAX_SCORE_BPS, MIN_HAND_SIZE, MulliganKeepCoach};
pub use digest::{fnv1a_64, json_digest};
pub use error::CoachError;
pub use showcase::{
    MulliganKeepCoachShowcase, showcase_mulligan_keep_coach, showcase_mulligan_keep_coach_json,
};
pub use types::{
    BottomChoice, BottomRecommendation, CardRole, ColorMask, EarlyCurveFlags, FactorId,
    FactorScore, FormatKind, HandCard, HandContext, HandEvaluation, LandTempo, ManaColor, ManaPips,
    MulliganCoachSnapshot, MulliganVerdict, SeatRole,
};
