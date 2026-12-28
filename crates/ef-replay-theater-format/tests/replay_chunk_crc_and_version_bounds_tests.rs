//! Integration tests for replay chunk version validation, payload length cap,
//! IEEE CRC-32 checksum verification, and strict sequence monotonicity.

use ef_replay_theater_format::{
    MAX_CHUNK_PAYLOAD_BYTES, REPLAY_CHUNK_CURRENT_VERSION, REPLAY_CHUNK_MIN_VERSION, REPLAY_MAGIC,
    ReplayChunkError, ReplayChunkHeader, ReplayChunkSequenceTracker,
    build_replay_chunk_header_pure, clamp_chunk_payload_len_pure, crc32_ieee_pure,
    is_chunk_version_supported_pure, validate_chunk_step_pure, validate_schema_version,
};

#[test]
fn crc32_matches_standard_vector_and_chunk_version_bounds_hold() {
    assert_eq!(crc32_ieee_pure(b""), 0x0000_0000);
    assert_eq!(crc32_ieee_pure(b"123456789"), 0xCBF4_3926);
    assert!(validate_schema_version(REPLAY_CHUNK_CURRENT_VERSION).is_ok());
    assert!(is_chunk_version_supported_pure(1, 1, 1));
    assert!(!is_chunk_version_supported_pure(0, 1, 1));
    assert!(!is_chunk_version_supported_pure(2, 1, 1));
    assert!(!is_chunk_version_supported_pure(1, 3, 2));
    assert_eq!(
        clamp_chunk_payload_len_pure(u32::MAX),
        MAX_CHUNK_PAYLOAD_BYTES
    );
}

#[test]
fn chunk_validator_rejects_magic_version_len_sequence_and_crc_errors() {
    let payload = b"frame-delta-payload";
    let h0 = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 10, payload)
        .expect("valid header");
    let t1 = validate_chunk_step_pure(ReplayChunkSequenceTracker::default(), h0, payload)
        .expect("valid chunk 0");
    assert!(t1.has_seen_chunk);
    assert_eq!(t1.last_sequence, 10);
    assert_eq!(t1.chunks_accepted, 1);
    assert_eq!(t1.total_payload_bytes, payload.len() as u64);

    // Valid strictly increasing second chunk succeeds.
    let p2 = b"frame-delta-2";
    let h1 = build_replay_chunk_header_pure(REPLAY_CHUNK_CURRENT_VERSION, 11, p2)
        .expect("valid header 2");
    let t2 = validate_chunk_step_pure(t1, h1, p2).expect("valid chunk 1");
    assert_eq!(t2.last_sequence, 11);
    assert_eq!(t2.chunks_accepted, 2);

    // Magic mismatch.
    let bad_magic = ReplayChunkHeader {
        magic: *b"NOPE",
        ..h1
    };
    assert_eq!(
        validate_chunk_step_pure(t2, bad_magic, p2),
        Err(ReplayChunkError::MagicMismatch)
    );

    // Version out of bounds.
    let bad_ver = ReplayChunkHeader {
        version: REPLAY_CHUNK_CURRENT_VERSION + 1,
        sequence: 12,
        ..h1
    };
    assert_eq!(
        validate_chunk_step_pure(t2, bad_ver, p2),
        Err(ReplayChunkError::VersionOutOfBounds {
            version: REPLAY_CHUNK_CURRENT_VERSION + 1,
            min: REPLAY_CHUNK_MIN_VERSION,
            max: REPLAY_CHUNK_CURRENT_VERSION,
        })
    );

    // Payload too large.
    let too_big = ReplayChunkHeader {
        magic: REPLAY_MAGIC,
        version: REPLAY_CHUNK_CURRENT_VERSION,
        sequence: 12,
        payload_len: MAX_CHUNK_PAYLOAD_BYTES + 1,
        crc32: 0,
    };
    assert_eq!(
        validate_chunk_step_pure(t2, too_big, p2),
        Err(ReplayChunkError::PayloadTooLarge {
            len: MAX_CHUNK_PAYLOAD_BYTES + 1,
            max: MAX_CHUNK_PAYLOAD_BYTES,
        })
    );

    // Actual payload length mismatch.
    let short_payload = b"short";
    let h_mismatch = ReplayChunkHeader { sequence: 12, ..h1 };
    assert_eq!(
        validate_chunk_step_pure(t2, h_mismatch, short_payload),
        Err(ReplayChunkError::PayloadLengthMismatch {
            header_len: p2.len() as u32,
            actual_len: short_payload.len(),
        })
    );

    // Non-monotonic sequence (duplicate seq 11).
    assert_eq!(
        validate_chunk_step_pure(t2, h1, p2),
        Err(ReplayChunkError::SequenceNotMonotonic {
            last_seq: 11,
            got_seq: 11,
        })
    );

    // Corrupted payload triggers CRC-32 mismatch.
    let corrupted = b"frame-delta-3";
    let h_crc = ReplayChunkHeader { sequence: 12, ..h1 };
    assert_eq!(
        validate_chunk_step_pure(t2, h_crc, corrupted),
        Err(ReplayChunkError::ChecksumMismatch {
            expected: h1.crc32,
            actual: crc32_ieee_pure(corrupted),
        })
    );
}
