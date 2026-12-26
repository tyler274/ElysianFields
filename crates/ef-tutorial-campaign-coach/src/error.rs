//! Typed errors emitted by the guided tutorial campaign coach.

use thiserror::Error;

use crate::lessons::CoachLessonKind;

/// Errors returned by [`crate::TutorialCoachSession`] and report serialization helpers.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TutorialCoachError {
    /// Requested lesson identifier does not exist in the 5-lesson coach catalog.
    #[error("unknown tutorial coach lesson `{lesson_id}`")]
    UnknownLesson {
        /// Unrecognized lesson slug or identifier.
        lesson_id: String,
    },
    /// An operation requiring an active lesson was invoked with no lesson selected.
    #[error("no tutorial lesson is currently active")]
    NoActiveLesson,
    /// Attempted to advance or request a demonstration on an already completed lesson.
    #[error("tutorial lesson {lesson:?} is already complete")]
    LessonAlreadyComplete {
        /// Completed lesson kind.
        lesson: CoachLessonKind,
    },
    /// Undo was requested when no earlier checkpoint exists in the history stack.
    #[error("no undo checkpoint is available to restore")]
    NoUndoCheckpoint,
    /// A specific checkpoint identifier was not found on the undo stack.
    #[error("undo checkpoint {checkpoint_id} was not found")]
    InvalidCheckpointId {
        /// Missing checkpoint identifier.
        checkpoint_id: u64,
    },
    /// Requested step index fell outside the lesson's step bounds.
    #[error("step index {index} out of bounds for lesson {lesson:?} (len={max})")]
    InvalidStepIndex {
        /// Target lesson kind.
        lesson: CoachLessonKind,
        /// Out-of-bounds index.
        index: usize,
        /// Total step count in the lesson.
        max: usize,
    },
    /// Empty or whitespace-only action identifier supplied to step validation.
    #[error("action identifier must not be empty")]
    EmptyActionId,
    /// Failure returned by the underlying `ef-interactive-duel` session.
    #[error("interactive duel error: {0}")]
    Interactive(String),
    /// Failure returned by `ef-playable-shell` save verification or recovery.
    #[error(transparent)]
    Shell(#[from] ef_playable_shell::ShellError),
    /// Failure returned by `ef-mtg-tutorial::GuidanceDirector`.
    #[error("guidance director error: {0}")]
    Director(String),
    /// JSON serialization or deserialization failure.
    #[error("serialization error: {0}")]
    Serialization(String),
}

impl From<ef_interactive_duel::InteractiveError> for TutorialCoachError {
    fn from(err: ef_interactive_duel::InteractiveError) -> Self {
        Self::Interactive(err.to_string())
    }
}

impl From<ef_mtg_tutorial::DirectorError> for TutorialCoachError {
    fn from(err: ef_mtg_tutorial::DirectorError) -> Self {
        Self::Director(err.to_string())
    }
}

impl From<serde_json::Error> for TutorialCoachError {
    fn from(err: serde_json::Error) -> Self {
        Self::Serialization(err.to_string())
    }
}
