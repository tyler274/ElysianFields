//! Typed error definitions for stack, trigger ordering, priority, and target selection UX.

use thiserror::Error;

use crate::types::{SeatId, StackItemId};

/// Errors returned by stack, trigger queue, priority, and selection operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StackUxError {
    #[error("stack item {0} not found")]
    StackItemNotFound(StackItemId),
    #[error("stack is empty")]
    EmptyStack,
    #[error("trigger queue cannot be empty")]
    EmptyTriggerQueue,
    #[error("duplicate trigger id '{0}' in trigger queue")]
    DuplicateTriggerId(String),
    #[error("trigger id '{0}' must not be empty")]
    EmptyTriggerId(String),
    #[error(
        "trigger '{trigger_id}' is controlled by seat {actual}, expected owner seat {expected}"
    )]
    TriggerOwnerMismatch {
        trigger_id: String,
        expected: SeatId,
        actual: SeatId,
    },
    #[error("trigger index {index} out of bounds for queue of length {len}")]
    TriggerIndexOutOfBounds { index: usize, len: usize },
    #[error("trigger '{0}' not found in queue")]
    TriggerNotFound(String),
    #[error("trigger queue for seat {0} is already empty or missing")]
    MissingTriggerQueue(SeatId),
    #[error("trigger queue for seat {0} has not been confirmed yet")]
    TriggerQueueNotConfirmed(SeatId),
    #[error("selection session already active for stack item {0}")]
    SelectionAlreadyActive(StackItemId),
    #[error("no active target/modal selection session")]
    NoActiveSelection,
    #[error("target '{0}' is not a known candidate")]
    UnknownTarget(String),
    #[error("target '{target_id}' is illegal: {reason}")]
    IllegalTarget { target_id: String, reason: String },
    #[error("duplicate target '{0}' is not allowed")]
    DuplicateTarget(String),
    #[error("cannot select more than {max} targets")]
    TooManyTargets { max: usize },
    #[error("selected {selected} targets, but at least {min} required")]
    TooFewTargets { selected: usize, min: usize },
    #[error("modal option index {0} is out of range")]
    InvalidModalOption(usize),
    #[error("duplicate modal option {0} is not allowed")]
    DuplicateModalOption(usize),
    #[error("cannot select more than {max} modes")]
    TooManyModes { max: usize },
    #[error("selected {selected} modes, but at least {min} required")]
    TooFewModes { selected: usize, min: usize },
    #[error("entwine is not available for this modal spell")]
    EntwineUnavailable,
    #[error("spell does not have an X cost")]
    NoXCost,
    #[error("X value {requested} exceeds maximum affordable X ({max_affordable})")]
    XOutOfRange { requested: u32, max_affordable: u32 },
    #[error("alternative cost index {0} is out of range")]
    InvalidAlternativeCost(usize),
    #[error("additional cost index {0} is out of range")]
    InvalidAdditionalCost(usize),
    #[error("ability yield key must not be empty")]
    EmptyAbilityKey,
    #[error("invalid JSON state: {0}")]
    InvalidJson(String),
}
