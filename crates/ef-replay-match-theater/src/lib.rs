//! Interactive Match Replay Theater & Post-Game Commander Analytics Engine.
//!
//! Designed to be completely `wasm32-unknown-unknown`-clean (zero `std::net`, zero filesystem
//! I/O, zero unsafe code) while staying wire-compatible with `.efreplay` JSONL transcripts
//! produced by the dedicated Commander server.

#![forbid(unsafe_code)]

pub mod analytics;
pub mod highlights;
pub mod perspective;
pub mod player;
pub mod schema;
pub mod showcase;

pub use analytics::{
    CommanderDamageMatrix, CommanderDamageMatrixEntry, MAX_MATRIX_SEATS, MvpCardHighlight,
    PostGameAnalytics, SeatAnalytics, SeatLifePoint, TurnLifePoint, compute_analytics_digest,
};
pub use highlights::{HighlightKind, HighlightMarker};
pub use perspective::{
    PerspectiveMode, TheaterCardView, TheaterFrameView, TheaterSeatView, build_theater_frame_view,
};
pub use player::{
    DEFAULT_CHECKPOINT_INTERVAL, PlaybackControl, PlaybackSpeed, PlaybackState,
    ReplayControlOutcome, ReplayKeyframe, ReplayTheaterPlayer,
};
pub use schema::{
    ParsedReplay, REPLAY_FORMAT_VERSION, ReplayCommandRecord, ReplayFooter, ReplayHeader,
    ReplayLine, ReplayTheaterError, apply_starting_life, export_efreplay_jsonl,
    parse_efreplay_jsonl,
};
pub use showcase::{
    ReplayMatchTheaterShowcase, showcase_replay_match_theater, showcase_replay_match_theater_json,
};
