//! Pure-integer replay chunk header version validation, payload length ceiling
//! clamping, IEEE CRC-32 checksum verification, and monotonic sequence tracking.
//!
//! Reuses [`REPLAY_MAGIC`], [`REPLAY_SCHEMA_VERSION`], [`MIN_SUPPORTED_SCHEMA_VERSION`],
//! [`MAX_SUPPORTED_SCHEMA_VERSION`], and [`MAX_ARCHIVE_PAYLOAD_BYTES`] from [`crate::format`].
//! Zero floats, zero unordered maps, zero-Bevy, `wasm32`-clean, and strictly deterministic.

use serde::{Deserialize, Serialize};

use crate::format::{
    MAX_ARCHIVE_PAYLOAD_BYTES, MAX_SUPPORTED_SCHEMA_VERSION, MIN_SUPPORTED_SCHEMA_VERSION,
    REPLAY_MAGIC, REPLAY_SCHEMA_VERSION,
};

/// Lowest chunk header version accepted by this decoder.
pub const REPLAY_CHUNK_MIN_VERSION: u16 = MIN_SUPPORTED_SCHEMA_VERSION;

/// Current chunk header version produced by this encoder.
pub const REPLAY_CHUNK_CURRENT_VERSION: u16 = REPLAY_SCHEMA_VERSION;

/// Maximum permitted byte length of a single streaming replay chunk (256 KiB).
pub const MAX_CHUNK_PAYLOAD_BYTES: u32 = 256 * 1024;

/// Reflected IEEE 802.3 CRC-32 polynomial.
pub const CRC32_IEEE_POLY: u32 = 0xEDB8_8320;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const REPLAY_CHUNK_KANI_HARNESS_COUNT: usize = 2;

/// Validation error returned when verifying a replay chunk header or payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayChunkError {
    /// Header magic bytes do not match [`REPLAY_MAGIC`].
    MagicMismatch,
    /// Header version is outside `[min, max]`.
    VersionOutOfBounds { version: u16, min: u16, max: u16 },
    /// Declared payload length exceeds [`MAX_CHUNK_PAYLOAD_BYTES`].
    PayloadTooLarge { len: u32, max: u32 },
    /// Actual payload byte slice length does not match `header.payload_len`.
    PayloadLengthMismatch { header_len: u32, actual_len: usize },
    /// Payload IEEE CRC-32 checksum does not match `header.crc32`.
    ChecksumMismatch { expected: u32, actual: u32 },
    /// Chunk sequence number did not strictly increase past the prior chunk.
    SequenceNotMonotonic { last_seq: u64, got_seq: u64 },
}

/// Fixed metadata header describing one integrity-checked streaming replay chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayChunkHeader {
    /// Four-byte magic prefix matching [`REPLAY_MAGIC`].
    pub magic: [u8; 4],
    /// Chunk schema version (`min_supported..=current`).
    pub version: u16,
    /// Strictly increasing chunk sequence identifier.
    pub sequence: u64,
    /// Declared payload byte length (`<= MAX_CHUNK_PAYLOAD_BYTES`).
    pub payload_len: u32,
    /// Expected IEEE 802.3 CRC-32 checksum over the payload bytes.
    pub crc32: u32,
}

/// Monotonic streaming state updated only after a chunk passes every check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ReplayChunkSequenceTracker {
    /// True once at least one chunk has been accepted.
    pub has_seen_chunk: bool,
    /// Sequence number of the most recently accepted chunk.
    pub last_sequence: u64,
    /// Total count of validated chunks accepted.
    pub chunks_accepted: u64,
    /// Cumulative payload bytes accepted across the stream.
    pub total_payload_bytes: u64,
}

/// Computes the standard IEEE 802.3 CRC-32 checksum (`"123456789"` -> `0xCBF4_3926`).
#[must_use]
pub const fn crc32_ieee_pure(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    let mut idx: usize = 0;
    while idx < bytes.len() {
        crc ^= bytes[idx] as u32;
        let mut bit: u8 = 0;
        while bit < 8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ CRC32_IEEE_POLY;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        idx += 1;
    }
    crc ^ 0xFFFF_FFFF
}

/// Clamps a declared chunk payload length into `0..=MAX_CHUNK_PAYLOAD_BYTES`.
#[must_use]
pub const fn clamp_chunk_payload_len_pure(raw_len: u32) -> u32 {
    if raw_len > MAX_CHUNK_PAYLOAD_BYTES {
        MAX_CHUNK_PAYLOAD_BYTES
    } else {
        raw_len
    }
}

/// Returns `true` iff `min_supported <= current` and `version` lies inside
/// `[min_supported, current]`.
#[must_use]
pub const fn is_chunk_version_supported_pure(
    version: u16,
    min_supported: u16,
    current: u16,
) -> bool {
    min_supported <= current && version >= min_supported && version <= current
}

/// Validates `version` against `[REPLAY_CHUNK_MIN_VERSION, MAX_SUPPORTED_SCHEMA_VERSION]`.
pub const fn validate_chunk_version_pure(version: u16) -> Result<(), ReplayChunkError> {
    if !is_chunk_version_supported_pure(
        version,
        REPLAY_CHUNK_MIN_VERSION,
        MAX_SUPPORTED_SCHEMA_VERSION,
    ) {
        return Err(ReplayChunkError::VersionOutOfBounds {
            version,
            min: REPLAY_CHUNK_MIN_VERSION,
            max: MAX_SUPPORTED_SCHEMA_VERSION,
        });
    }
    Ok(())
}

/// Builds a checked [`ReplayChunkHeader`] for `payload` after validating version and cap.
pub const fn build_replay_chunk_header_pure(
    version: u16,
    sequence: u64,
    payload: &[u8],
) -> Result<ReplayChunkHeader, ReplayChunkError> {
    if let Err(err) = validate_chunk_version_pure(version) {
        return Err(err);
    }
    if payload.len() > MAX_CHUNK_PAYLOAD_BYTES as usize {
        return Err(ReplayChunkError::PayloadTooLarge {
            len: if payload.len() > u32::MAX as usize {
                u32::MAX
            } else {
                payload.len() as u32
            },
            max: MAX_CHUNK_PAYLOAD_BYTES,
        });
    }
    Ok(ReplayChunkHeader {
        magic: REPLAY_MAGIC,
        version,
        sequence,
        payload_len: payload.len() as u32,
        crc32: crc32_ieee_pure(payload),
    })
}

/// Validates a chunk header/payload pair fail-closed against magic, version bounds,
/// payload length ceiling, exact slice length, strict sequence monotonicity, and IEEE CRC-32.
pub const fn validate_chunk_step_pure(
    mut tracker: ReplayChunkSequenceTracker,
    header: ReplayChunkHeader,
    payload: &[u8],
) -> Result<ReplayChunkSequenceTracker, ReplayChunkError> {
    if header.magic[0] != REPLAY_MAGIC[0]
        || header.magic[1] != REPLAY_MAGIC[1]
        || header.magic[2] != REPLAY_MAGIC[2]
        || header.magic[3] != REPLAY_MAGIC[3]
    {
        return Err(ReplayChunkError::MagicMismatch);
    }
    if let Err(err) = validate_chunk_version_pure(header.version) {
        return Err(err);
    }
    if header.payload_len > MAX_CHUNK_PAYLOAD_BYTES
        || (header.payload_len as usize) > MAX_ARCHIVE_PAYLOAD_BYTES
    {
        return Err(ReplayChunkError::PayloadTooLarge {
            len: header.payload_len,
            max: MAX_CHUNK_PAYLOAD_BYTES,
        });
    }
    if payload.len() != header.payload_len as usize {
        return Err(ReplayChunkError::PayloadLengthMismatch {
            header_len: header.payload_len,
            actual_len: payload.len(),
        });
    }
    if tracker.has_seen_chunk && header.sequence <= tracker.last_sequence {
        return Err(ReplayChunkError::SequenceNotMonotonic {
            last_seq: tracker.last_sequence,
            got_seq: header.sequence,
        });
    }
    let actual_crc = crc32_ieee_pure(payload);
    if actual_crc != header.crc32 {
        return Err(ReplayChunkError::ChecksumMismatch {
            expected: header.crc32,
            actual: actual_crc,
        });
    }

    tracker.has_seen_chunk = true;
    tracker.last_sequence = header.sequence;
    tracker.chunks_accepted = tracker.chunks_accepted.saturating_add(1);
    tracker.total_payload_bytes = tracker
        .total_payload_bytes
        .saturating_add(header.payload_len as u64);
    Ok(tracker)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_chunk_version_and_payload_bounds_fail_closed() {
        let ver: u16 = kani::any();
        let min_v: u16 = kani::any();
        let cur_v: u16 = kani::any();
        let raw_len: u32 = kani::any();

        assert!(
            is_chunk_version_supported_pure(ver, min_v, cur_v)
                == (min_v <= cur_v && ver >= min_v && ver <= cur_v)
        );
        assert!(clamp_chunk_payload_len_pure(raw_len) <= MAX_CHUNK_PAYLOAD_BYTES);

        let tracker = ReplayChunkSequenceTracker::default();
        let hdr = ReplayChunkHeader {
            magic: REPLAY_MAGIC,
            version: ver,
            sequence: 0,
            payload_len: raw_len,
            crc32: 0,
        };
        if ver < REPLAY_CHUNK_MIN_VERSION || ver > MAX_SUPPORTED_SCHEMA_VERSION {
            assert!(matches!(
                validate_chunk_step_pure(tracker, hdr, &[]),
                Err(ReplayChunkError::VersionOutOfBounds { .. })
            ));
        } else if raw_len > MAX_CHUNK_PAYLOAD_BYTES {
            assert!(matches!(
                validate_chunk_step_pure(tracker, hdr, &[]),
                Err(ReplayChunkError::PayloadTooLarge { .. })
            ));
        }
    }

    #[kani::proof]
    fn kani_chunk_crc_and_monotonic_sequence_enforced() {
        let payload: [u8; 4] = kani::any();
        let flip_idx: usize = kani::any();
        let flip_bit: u8 = kani::any();
        let seq_a: u64 = kani::any();
        let seq_b: u64 = kani::any();

        let header =
            build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, seq_a, &payload).unwrap();
        let t1 = validate_chunk_step_pure(ReplayChunkSequenceTracker::default(), header, &payload)
            .unwrap();
        assert!(t1.has_seen_chunk);
        assert!(t1.last_sequence == seq_a);
        assert!(t1.chunks_accepted == 1);

        // Single-bit corruption in any byte of the payload always fails CRC-32.
        let mut corrupted = payload;
        let idx = flip_idx % 4;
        corrupted[idx] ^= 1u8 << (flip_bit % 8);
        let next_hdr = ReplayChunkHeader {
            sequence: seq_a.saturating_add(1),
            ..header
        };
        if seq_a < u64::MAX {
            assert!(matches!(
                validate_chunk_step_pure(t1, next_hdr, &corrupted),
                Err(ReplayChunkError::ChecksumMismatch { .. })
            ));
        }

        // Non-monotonic sequence always fails closed.
        if seq_b <= seq_a {
            let bad_seq_hdr = ReplayChunkHeader {
                sequence: seq_b,
                ..header
            };
            assert!(matches!(
                validate_chunk_step_pure(t1, bad_seq_hdr, &payload),
                Err(ReplayChunkError::SequenceNotMonotonic { .. })
            ));
        }
    }
}
