//! Typed error definitions for the versioned replay theater format.

use thiserror::Error;

/// Top-level typed error returned by `ef-replay-theater-format` operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReplayTheaterError {
    /// Archive header magic bytes did not match [`crate::format::REPLAY_MAGIC`].
    #[error("invalid replay magic bytes: got {got:?}")]
    BadMagic {
        /// Bytes read from header offset `[0..4]`.
        got: [u8; 4],
    },
    /// Archive schema version is older than the minimum supported version.
    #[error("replay schema version {got} is older than minimum supported {min_supported}")]
    SchemaTooOld {
        /// Lowest schema version this build can decode.
        min_supported: u16,
        /// Version declared inside the archive header.
        got: u16,
    },
    /// Archive schema version is newer than the maximum supported version.
    #[error("replay schema version {got} is newer than maximum supported {max_supported}")]
    SchemaTooNew {
        /// Highest schema version this build can decode.
        max_supported: u16,
        /// Version declared inside the archive header.
        got: u16,
    },
    /// Header reserved bytes contained non-zero data.
    #[error("replay header reserved bytes must be zero, got {got:#06x}")]
    NonZeroReserved {
        /// Value found in reserved header field.
        got: u16,
    },
    /// Binary input buffer was shorter than the fixed archive header.
    #[error("replay archive truncated: got {actual} bytes, expected at least {expected_min}")]
    TruncatedArchive {
        /// Minimum required byte length.
        expected_min: usize,
        /// Actual byte length supplied.
        actual: usize,
    },
    /// Serialized payload exceeded [`crate::format::MAX_ARCHIVE_PAYLOAD_BYTES`].
    #[error("replay payload too large: {actual} bytes exceeds max {max}")]
    PayloadTooLarge {
        /// Declared or encoded payload size.
        actual: usize,
        /// Configured ceiling.
        max: usize,
    },
    /// Header payload length did not match trailing byte slice length.
    #[error("replay payload length mismatch: header declares {header_len}, got {actual_len}")]
    PayloadLengthMismatch {
        /// Byte count recorded in the archive header.
        header_len: usize,
        /// Trailing byte count actually present.
        actual_len: usize,
    },
    /// FNV-1a integrity digest verification failed (corruption or tampering).
    #[error("replay digest mismatch: expected {expected:#018x}, actual {actual:#018x}")]
    DigestMismatch {
        /// Expected digest recorded in the header.
        expected: u64,
        /// Digest computed over header prefix and payload bytes.
        actual: u64,
    },
    /// Header metadata contradicted the decoded archive body.
    #[error(
        "replay header field '{field}' disagrees with archive body: header={header}, body={body}"
    )]
    HeaderBodyMismatch {
        /// Name of the mismatched field.
        field: &'static str,
        /// Value stored in the binary header.
        header: String,
        /// Value stored in the JSON body.
        body: String,
    },
    /// Archive did not define any player seats.
    #[error("replay archive must define at least one player seat")]
    EmptySeats,
    /// Archive exceeded [`crate::format::MAX_REPLAY_SEATS`].
    #[error("replay seat count {count} exceeds maximum {max}")]
    TooManySeats {
        /// Seat count supplied.
        count: usize,
        /// Supported upper bound.
        max: usize,
    },
    /// Two seat entries shared the same `seat_id`.
    #[error("duplicate replay seat id: {seat_id}")]
    DuplicateSeat {
        /// Colliding seat identifier.
        seat_id: u8,
    },
    /// Referenced seat ID does not exist in this archive.
    #[error("invalid seat id {seat_id} for archive with {seat_count} seat(s)")]
    InvalidSeatId {
        /// Invalid seat ID.
        seat_id: u8,
        /// Number of seats registered in the archive.
        seat_count: usize,
    },
    /// Keyframe interval was zero.
    #[error("keyframe interval must be greater than zero, got {interval}")]
    InvalidKeyframeInterval {
        /// Supplied keyframe interval.
        interval: u32,
    },
    /// Delta frame tick regressed below the preceding frame tick.
    #[error("non-monotonic replay frame tick: prev={prev_tick}, got={got_tick}")]
    NonMonotonicFrame {
        /// Tick of the previous frame.
        prev_tick: u64,
        /// Tick of the out-of-order frame.
        got_tick: u64,
    },
    /// Delta frame sequence number failed to strictly advance.
    #[error("non-monotonic replay frame sequence: prev={prev_seq}, got={got_seq}")]
    NonMonotonicSequence {
        /// Sequence number of the previous frame.
        prev_seq: u64,
        /// Sequence number of the offending frame.
        got_seq: u64,
    },
    /// Keyframe metadata violated structural ordering or bounds invariants.
    #[error("corrupted keyframe at tick {tick}: {reason}")]
    CorruptedKeyframe {
        /// Tick associated with the invalid keyframe.
        tick: u64,
        /// Human-readable reason.
        reason: String,
    },
    /// Keyframe snapshot digest did not match deterministic replay from `initial_state`.
    #[error(
        "keyframe state digest mismatch at tick {tick}: expected {expected_digest:#018x}, actual {actual_digest:#018x}"
    )]
    KeyframeMismatch {
        /// Tick of the mismatched keyframe.
        tick: u64,
        /// Digest recorded inside the keyframe entry.
        expected_digest: u64,
        /// Digest produced by deterministic replay.
        actual_digest: u64,
    },
    /// Requested seek tick fell outside the archive's valid tick bounds.
    #[error("seek tick {requested_tick} out of bounds [{min_tick}, {max_tick}]")]
    SeekOutOfRange {
        /// Target tick supplied by the caller.
        requested_tick: u64,
        /// Initial tick of the archive.
        min_tick: u64,
        /// Final tick recorded in the archive.
        max_tick: u64,
    },
    /// Requested frame index fell outside `0..deltas.len()`.
    #[error("seek frame index {requested_index} out of bounds for {frame_count} frame(s)")]
    FrameIndexOutOfRange {
        /// Target frame index.
        requested_index: usize,
        /// Total number of delta frames.
        frame_count: usize,
    },
    /// Attempted a frame-level operation on an archive with no delta frames.
    #[error("replay archive contains no delta frames")]
    EmptyReplay,
    /// Commentary marker tick interval had `tick_start > tick_end`.
    #[error("commentary marker '{marker_id}' has invalid range [{tick_start}, {tick_end}]")]
    InvalidMarkerRange {
        /// Offending marker identifier.
        marker_id: String,
        /// Marker start tick.
        tick_start: u64,
        /// Marker end tick.
        tick_end: u64,
    },
    /// Commentary marker text or identifier was empty.
    #[error("commentary marker '{marker_id}' must have non-empty id, speaker, and text")]
    EmptyMarkerText {
        /// Offending marker identifier.
        marker_id: String,
    },
    /// Duplicate commentary marker identifier.
    #[error("duplicate commentary marker id: '{marker_id}'")]
    DuplicateMarkerId {
        /// Colliding marker identifier.
        marker_id: String,
    },
    /// Hidden information access violated the requested view scope.
    #[error("hidden-info policy violation for view '{view}': {reason}")]
    ForbiddenRedactionLeak {
        /// View scope label.
        view: String,
        /// Description of the blocked leak.
        reason: String,
    },
    /// Seat validation delegated to `ef-net-transport` rejected the identifier.
    #[error("transport validation error: {0}")]
    TransportValidation(String),
    /// JSON serialization or deserialization failed.
    #[error("replay serialization error: {0}")]
    Serialization(String),
    /// Highlight reel conversion into `ef-spectator-broadcast-ui` failed.
    #[error("highlight reel error: {0}")]
    HighlightReel(String),
}
