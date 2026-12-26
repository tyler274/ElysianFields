//! Versioned replay theater format with keyframes, deterministic seek/scrub,
//! hidden-info redaction, and commentary markers.

#![forbid(unsafe_code)]

pub mod commentary;
pub mod error;
pub mod format;
pub mod redaction;
pub mod report;
pub mod scrub;

pub use commentary::{CommentaryMarker, CommentaryRole, CommentaryTrack};
pub use error::ReplayTheaterError;
pub use format::{
    FLAG_HAS_COMMENTARY, FLAG_REDACTED_EXPORT, MAX_ARCHIVE_PAYLOAD_BYTES, MAX_REPLAY_SEATS,
    MAX_SUPPORTED_SCHEMA_VERSION, MIN_SUPPORTED_SCHEMA_VERSION, REPLAY_HEADER_LEN, REPLAY_MAGIC,
    REPLAY_SCHEMA_VERSION, ReplayArchiveBuilder, ReplayArchiveV1, ReplayDelta, ReplayDeltaKind,
    ReplayHeader, ReplayKeyframe, ReplaySeat, ReplayState, SeatState, compute_archive_digest,
    format_from_tag, format_to_tag, validate_replay_actor, validate_schema_version,
};
pub use redaction::{
    RedactedReplayFrame, RedactedSeatState, ReplayViewScope, redact_state, verify_no_hidden_leak,
};
pub use report::{
    ReplayTheaterReport, run_replay_theater_showcase, run_replay_theater_showcase_json,
};
pub use scrub::{
    ReplayScrubber, SeekParitySummary, SeekResult, full_replay_to_tick,
    verify_all_ticks_seek_parity,
};
