//! Typed errors emitted by the Divergent Universe Equation and run engine.

use thiserror::Error;

use crate::curios::CurioId;
use crate::equations::{BlessingId, EquationId};
use crate::occurrences::OccurrenceId;
use crate::paths::{PathId, SpoilerTier};

/// Errors produced when validating or advancing a Divergent Universe run.
#[derive(Debug, Error)]
pub enum DivergentError {
    /// Ascension tier was outside the supported `0..=20` range.
    #[error("invalid ascension level {0}; expected 0..=20")]
    InvalidAscension(u8),
    /// A blessing with the same identifier is already held in the run.
    #[error("duplicate blessing {0}")]
    DuplicateBlessing(BlessingId),
    /// Referenced blessing identifier is not present in the run or catalog.
    #[error("unknown blessing {0}")]
    UnknownBlessing(BlessingId),
    /// An equation with the same identifier is already tracked in the run.
    #[error("duplicate equation {0}")]
    DuplicateEquation(EquationId),
    /// Referenced equation identifier is not present in the run.
    #[error("unknown equation {0}")]
    UnknownEquation(EquationId),
    /// A curio with the same identifier is already held in the run.
    #[error("duplicate curio {0}")]
    DuplicateCurio(CurioId),
    /// Referenced curio identifier is not present in the run or catalog.
    #[error("unknown curio {0}")]
    UnknownCurio(CurioId),
    /// Referenced occurrence identifier is not present in the catalog.
    #[error("unknown occurrence {0}")]
    UnknownOccurrence(OccurrenceId),
    /// Selected occurrence choice index exceeded available choices.
    #[error("invalid choice index {index} for occurrence {occurrence_id} (count: {choice_count})")]
    InvalidChoiceIndex {
        /// Identifier of the occurrence being resolved.
        occurrence_id: OccurrenceId,
        /// Requested zero-based choice index.
        index: usize,
        /// Total number of choices offered by the occurrence.
        choice_count: usize,
    },
    /// Player lacked enough cosmic fragments to pay a cost.
    #[error("insufficient fragments: required {required}, available {available}")]
    InsufficientFragments {
        /// Cost demanded by the action.
        required: u32,
        /// Current fragment balance.
        available: u32,
    },
    /// Player lacked enough HP above 1 to pay a non-lethal health cost.
    #[error("insufficient hp to pay cost {required}; current hp is {available}")]
    InsufficientHp {
        /// Health cost demanded by the action.
        required: u32,
        /// Current player HP.
        available: i32,
    },
    /// Content exceeded the run's configured spoiler safety tier.
    #[error("path {path} exceeds allowed spoiler tier {max_tier:?}")]
    PathSpoilerBlocked {
        /// Path blocked by the spoiler guard.
        path: PathId,
        /// Active spoiler tier ceiling for the run.
        max_tier: SpoilerTier,
    },
    /// Occurrence exceeded the run's configured spoiler safety tier.
    #[error("occurrence {occurrence_id} exceeds allowed spoiler tier {max_tier:?}")]
    OccurrenceSpoilerBlocked {
        /// Occurrence blocked by the spoiler guard.
        occurrence_id: OccurrenceId,
        /// Active spoiler tier ceiling for the run.
        max_tier: SpoilerTier,
    },
    /// Attempted to mutate a run that has already reached victory or defeat.
    #[error("run has already ended and cannot accept further actions")]
    RunAlreadyEnded,
    /// JSON serialization or deserialization failed.
    #[error("json serialization error")]
    Serialization(#[from] serde_json::Error),
}
