//! End-to-end interactive match session controller, deterministic replays, and Arena parity matrix.
#![forbid(unsafe_code)]

pub mod commander_mechanics_bridge;
pub mod parity;
pub mod priority_pass_and_turn_clock_bounds;
pub mod replay;
pub mod session;

pub use commander_mechanics_bridge::{MatchMechanicsSnapshot, MatchMechanicsState};
pub use parity::{
    ArenaParityMatrix, ParityAxisKind, ParityAxisResult, evaluate_arena_parity_matrix,
};
pub use priority_pass_and_turn_clock_bounds::{
    ClockTickOutcome, MAX_MATCH_SEATS, MAX_STACK_DEPTH_BOUND, MAX_STEP_EXTENSION_SECS,
    MAX_TIMEOUT_STRIKES, MAX_TURN_CLOCK_SECS, MIN_MATCH_SEATS, MIN_TURN_CLOCK_SECS,
    PriorityActionOutcome, PriorityClockError, PriorityClockRing, SeatClockState, TurnStepKind,
    clamp_turn_clock_secs, count_alive_seats_pure, next_active_seat_in_ring,
    priority_pass_advance_pure, tick_seat_clock_pure,
};
pub use replay::{MatchTranscript, ReplayVerification, fnv1a_64, replay_transcript};
pub use session::{
    ArenaFrameSnapshot, LegalActionSnapshot, MatchCommand, MatchCommandOutcome, MatchController,
    MatchError, MatchFormatConfig, MatchPhase, MatchScoreboard, SeatControllerState,
    parse_step_key,
};
