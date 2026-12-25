//! End-to-end interactive match session controller, deterministic replays, and Arena parity matrix.
#![forbid(unsafe_code)]

pub mod parity;
pub mod replay;
pub mod session;

pub use parity::{
    ArenaParityMatrix, ParityAxisKind, ParityAxisResult, evaluate_arena_parity_matrix,
};
pub use replay::{MatchTranscript, ReplayVerification, fnv1a_64, replay_transcript};
pub use session::{
    ArenaFrameSnapshot, LegalActionSnapshot, MatchCommand, MatchCommandOutcome, MatchController,
    MatchError, MatchFormatConfig, MatchPhase, MatchScoreboard, SeatControllerState,
    parse_step_key,
};
