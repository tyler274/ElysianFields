//! Versioned replay theater format with keyframes, deterministic seek/scrub,
//! hidden-info redaction, and commentary markers.

#![forbid(unsafe_code)]

pub mod commander_privacy_and_ante_audit;
pub mod commentary;
pub mod error;
pub mod format;
pub mod frame_sequence_and_privacy_guard;
pub mod redaction;
pub mod replay_chunk_crc_and_version_bounds;
pub mod report;
pub mod scrub;

pub use commander_privacy_and_ante_audit::{
    AnteIntegrityManifest, REPLAY_PRIVACY_KANI_HARNESS_COUNT, REPLAY_SPOILER_BOOK_5A_INDEX,
    REPLAY_SPOILER_REDACTED_TOKEN, ReplayAnteOutcome, ReplaySeatPrivacyInput,
    ScrubbedReplaySeatView, build_ante_integrity_manifest, compute_scrubbed_exposure_counts,
    contains_replay_spoiler, enforce_zero_starter_and_design_loss, fold_confusable_ascii,
    normalize_spoiler_key, scrub_commentary_markers, scrub_commentary_spoiler_text,
    scrub_replay_seat_privacy,
};
pub use commentary::{CommentaryMarker, CommentaryRole, CommentaryTrack};
pub use error::ReplayTheaterError;
pub use format::{
    FLAG_HAS_COMMENTARY, FLAG_REDACTED_EXPORT, MAX_ARCHIVE_PAYLOAD_BYTES, MAX_REPLAY_SEATS,
    MAX_SUPPORTED_SCHEMA_VERSION, MIN_SUPPORTED_SCHEMA_VERSION, REPLAY_HEADER_LEN, REPLAY_MAGIC,
    REPLAY_SCHEMA_VERSION, ReplayArchiveBuilder, ReplayArchiveV1, ReplayDelta, ReplayDeltaKind,
    ReplayHeader, ReplayKeyframe, ReplaySeat, ReplayState, SeatState, compute_archive_digest,
    format_from_tag, format_to_tag, validate_replay_actor, validate_schema_version,
};
pub use frame_sequence_and_privacy_guard::{
    ClosedDecklistSeatSnapshot, CommentarySpoilerMode, DEFAULT_MAX_REPLAY_FRAMES, FrameGuardError,
    FrameStepVerdict, RedactedClosedDecklistSeat, ReplayFrameEnvelope, ReplayFrameGuard,
    ValidatedReplayFrame, check_frame_step, closed_replay_exposure, project_closed_decklist_seat,
    sanitize_replay_commentary,
};
pub use redaction::{
    RedactedReplayFrame, RedactedSeatState, ReplayViewScope, redact_state, verify_no_hidden_leak,
};
pub use replay_chunk_crc_and_version_bounds::{
    CRC32_IEEE_POLY, MAX_CHUNK_PAYLOAD_BYTES, REPLAY_CHUNK_CURRENT_VERSION,
    REPLAY_CHUNK_KANI_HARNESS_COUNT, REPLAY_CHUNK_MIN_VERSION, ReplayChunkError, ReplayChunkHeader,
    ReplayChunkSequenceTracker, build_replay_chunk_header_pure, clamp_chunk_payload_len_pure,
    crc32_ieee_pure, is_chunk_version_supported_pure, validate_chunk_step_pure,
    validate_chunk_version_pure,
};
pub use report::{
    ReplayTheaterReport, run_replay_theater_showcase, run_replay_theater_showcase_json,
};
pub use scrub::{
    ReplayScrubber, SeekParitySummary, SeekResult, full_replay_to_tick,
    verify_all_ticks_seek_parity,
};
