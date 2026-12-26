//! Cross-subsystem end-to-end QA soak harness and fail-closed release readiness scorecard.
#![forbid(unsafe_code)]

pub mod scorecard;
pub mod soak;

pub use scorecard::{
    ReleaseReadinessScorecard, VERIFIED_GAME_CRATES_COUNT, compute_release_readiness_scorecard,
};
pub use soak::{ExtendedQaSoakReport, SoakAxisKind, SoakAxisResult, run_extended_qa_soak};
